---
id: 01M9WP84QAW4FY69BMZQTFK2VW
item_id: 01M9V3K9V1F1DRQ764VJRGP0SQ
created_at: 2026-12-15T11:08:51.678348046Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, review-ready. Commit 0c16c6b9.

Change (src/repository/read): list_items, read_tickets_naming (graph.rs) and list_comments now read one Presentation and pass it to stored_items_with and stored_problems_with (new). substitute_observed takes the Presentation instead of calling presents_item_contexts. The unused presented_problems wrapper is removed; its doc moved to presented_problems_with. No output change.

Checks (all through devenv, whole tree): cargo check --all-features --locked, cargo fmt --check, cargo clippy --all-targets --all-features --locked -D warnings: clean.
Tests (MANYHANDS_REQUIRE_SANDBOX=0): read_items 95 passed, read_comments 24 passed, read_repository 38 passed, read_relationships 19 passed (it covers the graph.rs path). No new test: the change alters no output, and the number of queries is not observable without a test hook. No SSH target applies (no change under transport, remote, keys or local_sync). The fast tier was not run, as is not mine.

No follow-ups.

— implementer, implementer, Hopper