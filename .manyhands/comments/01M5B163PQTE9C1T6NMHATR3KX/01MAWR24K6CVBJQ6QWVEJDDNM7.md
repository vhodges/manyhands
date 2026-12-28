---
id: 01MAWR24K6CVBJQ6QWVEJDDNM7
item_id: 01M5B163PQTE9C1T6NMHATR3KX
created_at: 2026-12-27T21:56:18.688140551Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's finding (01MAWNQ0519BM9PHAD19NW9WJ0): `ever_held_item` (src/repository/discovery.rs) now walks the branch's own first-parent history, from HEAD back to the repository root's checked-out history, and counts the item as held if any of those commits holds it. A committed deletion therefore keeps the invalid entry. An unreadable commit, or a history over 1024 commits, counts as held. Only a branch that never held the item stays entry-less.

Test: a sixth row of `REASONS` in tests/read_items/invalid_context.rs, "a commit deleted the saved copy", runs for a ticket and a document. It fails without the fix. The never-saved flow keeps its existing coverage (`a_directory_no_branch_names_is_no_item` and the discovery unit tests).

Checks, with MANYHANDS_REQUIRE_SANDBOX=0 where tests ran:
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: all pass.
- `cargo test --locked --test e2e`: 5 passed.
- `--lib repository::discovery`: 60 passed. `--test discovery_rebuild`: 80 passed. `--test read_items`: 102 passed.
- No test skipped by the sandbox in these runs. Earlier runs' wider area tests (see previous comments) are unchanged by this one-function change.

Next: review. The CI run after publication is for the person who sets merge_approved.

— implementer, Hopper