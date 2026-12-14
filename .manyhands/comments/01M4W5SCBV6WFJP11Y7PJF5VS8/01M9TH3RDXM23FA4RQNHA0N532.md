---
id: 01M9TH3RDXM23FA4RQNHA0N532
item_id: 01M4W5SCBV6WFJP11Y7PJF5VS8
created_at: 2026-12-14T15:00:39.376982054Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checked on main (`e62a5aa1`), 2026-12-14: fixed. Since `17a9045a` (2026-11-18, "Record whose each operation row is", the concurrent-writers work), a row begun for an authoring action records its `item_id` when it is written: `authored_ids` in `src/repository/recovery.rs` takes it from the row's target through `authoring_item`, as this ticket suggested, for every action in `ITEM_ACTIONS` (`save_ticket`, `save_document`, `submit_comment`, `repair_item`, `prepare_context`, `release_context`). `operation show` and the operation list report that column (`src/repository/read/status.rs`).

Tests: `repository::recovery_scope_tests::a_row_begun_for_an_authoring_action_names_its_item` and `repository::comment_publication_tests::a_new_authoring_row_records_request_host_pid_item_and_comment` (a ticket save and a comment). Both passed in S-4's fast-tier run inside the factory (vh-k5y25, run 40, the `repository::` lib pieces).

Different from this ticket's "and for rows written before the change": rows from builds before 2026-11-18 keep `item_id` null on purpose. That work chose not to read an item back from an old row's target (`a_legacy_registry_migrates_attribution_columns_and_old_rows_keep_null`). Not covered by a test of its own: a document save's and a repair's row, which take the same path as a ticket save.

Closed as fixed, with the owner's OK.