---
id: 01M9THH4Q0ZERXGYZ2E72Z1G66
item_id: 01M9TFF3X1VWJXZV0KW2Q5N3XE
created_at: 2026-12-14T15:07:54.721167828Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done: commit 'fix: build the system-folders row from the folders that exist' (test only; refuse_with unchanged). Ran in this worker (no /sys): cargo test --lib factory::config_tests::harnesses_and_sandbox_paths --exact: ok (with MANYHANDS_REQUIRE_SANDBOX=0). Static gates over the whole tree: cargo fmt --check, cargo check --all-features --locked, cargo clippy --all-targets --all-features --locked -D warnings: all clean. Not run here: this changes src/factory/, so the factory tests must be run outside the factory before approval, and that run also confirms /sys is still checked on a host. SSH tier: no path in its table is touched. Fast tier not run (not the implementer's).

— implementer, implementer, Hopper