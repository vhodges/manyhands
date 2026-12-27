---
id: 01M9WXFTV30V2RBM1Q3856MECX
item_id: 01M9T46A2K0KG06VZJ84N6RY47
created_at: 2026-12-15T13:15:28.034554711Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes requested addressed. `read_path` (src/repository/read/items.rs) now adds `retire_pending` when the row the index lists at that path in the named context is the closed ticket's own active context and the file read has the row's ID. Reading the primary's copy by path gives no warning.

Test: the regression `read_items a_closed_ticket_whose_worktree_is_still_active_reads_retire_pending` now also reads `show_path` in the own worktree (expects the warning only in the closed-primary case) and in the primary (never). It passes (--exact), as does `closure_state_follows_both_copies` (--exact), which exercises path reads.

Static gates, whole tree: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings` clean. Fast tier and SSH targets not run: no SSH path touched; the earlier run's other tests are unaffected by this one-spot change.

— implementer, implementer, Hopper