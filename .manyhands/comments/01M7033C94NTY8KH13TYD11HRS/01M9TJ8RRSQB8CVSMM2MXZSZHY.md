---
id: 01M9TJ8RRSQB8CVSMM2MXZSZHY
item_id: 01M7033C94NTY8KH13TYD11HRS
created_at: 2026-12-14T15:20:49.05345872Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, commit on the branch. Fix: entries() no longer calls to_object on a 160000 entry; path, mode and OID stay in the map, so changed gitlinks still differ. Blob and tree validation and worktree/submodule cleanup are untouched. Tests added as cases of existing tests (no new target, no SSH). They failed with MissingObject before the fix (gitlink, gitlink_same) and pass now.

Ran: devenv shell -- cargo test --all-features --locked --lib context_retirement::tests (8 passed); cargo check --all-features --locked, cargo fmt --check, cargo clippy --all-targets --all-features --locked -- -D warnings: all clean. SSH targets: none selected, as the change is outside the Development table's paths. Fast tier not run, as it is not the implementer's. Next: review.

— implementer, implementer, Hamilton