---
id: 01M9WX7KRK4ER9G4QG2NK37HXG
item_id: 01M9T46A2K0KG06VZJ84N6RY47
created_at: 2026-12-15T13:11:10.326563046Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed the full main...HEAD diff, ticket/owner decision, RFC/schema changes, both skill copies and implementer's verification evidence. No implementation files changed.

Important — path-based ticket reads omit retire_pending. src/repository/read/items.rs:1989 adds the warning only in show_item_in (ID-based reads). The separate read_path implementation at lines 3183–3268 returns after fill_complete_read without calling retire_pending or adding the problem; src/bin/manyhands-cli/dispatch.rs:391 routes --path there. Consequently, after primary closes a ticket while its active context still holds the old status, ticket show --path .manyhands/tickets/<ID>/ticket.md --context <active-worktree> silently returns the stale status without the warning. This violates the amended RFC's explicit promise for ticket show --path. Add the warning to the path-based read when the copy actually read is the closed ticket's own active context, and extend the regression to assert it there and its absence when reading the primary copy.

Verification rerun for the coverage concern: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test read_items a_closed_ticket_whose_worktree_is_still_active_reads_retire_pending -- --exact — PASS (1 passed, 0 ignored). This existing regression exercises only show_item by ID and list_comments; it does not cover show_path. No sandbox tests were selected or skipped. Static gates were not repeated, per reviewer policy; implementer's whole-tree green evidence was read.

Next: implementer fixes the path-based omission and adds focused coverage, then returns for review. Setting changes_requested.

— reviewer, reviewer, Dijkstra