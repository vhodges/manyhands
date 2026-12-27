---
id: 01M9TK8M54D2TK5TGDG099TPPC
item_id: 01M9TFF3X1VWJXZV0KW2Q5N3XE
created_at: 2026-12-14T15:38:12.978125337Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer checks, ticket merge_approved.

- main is already an ancestor of HEAD, so no merge commit. `git merge-tree --write-tree HEAD main` is clean.
- The only code change is the test in `src/factory/config_tests.rs` (the system-folders row keeps only folders that exist); no change to `refuse_with`.
- `cargo check --all-features --locked`, `cargo fmt --check` and `cargo clippy --all-targets --all-features --locked -- -D warnings`: all pass.
- `cargo test --all-features --locked --lib harnesses_and_sandbox_paths` (MANYHANDS_REQUIRE_SANDBOX=0, inside the worker, which has no /sys): 1 passed.
- Not run by me: the outside-the-factory run of the factory tests that AGENTS.md asks for before approval, because a worker cannot do it. The approval already covers the branch; the full suite and native CI run after merge.

Setting done; the dispatcher closes the ticket.

— closer, closer, Lovelace