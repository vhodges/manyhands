---
id: 01M9TJRCSNDQZK3TENSNSFJJAF
item_id: 01M840VBMJGV95TW747SAZ4K52
created_at: 2026-12-14T15:29:21.518476795Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done and committed (c3d6ede4), except the `TRANSIENT_PROBLEM` item, which needs your decision.

Done:
- One rule, `read::Presentation` (src/repository/read/items.rs). The store check in src/repository.rs and `presented_problems` both call it. Own worktrees are matched by the stored item ID in both. A problem whose context row is missing now fails in both with an invalid-stored-data error. Before, the store check let it through.
- `stored_items` errors on a row without a presented flag instead of `unwrap_or(false)`.
- `index_status` reads the rule once for its three reads. `show_item`, the file read and the comment list read `DirtyContexts` once. `presents_item_contexts` now has a single caller that builds the rule.
- Table-driven test `repository::read::tests::presentation_applies_table_a_to_each_kind_of_row`: ok.
- Static gates across the tree: `cargo check`, `cargo fmt --check` and `cargo clippy -D warnings` are clean.
- Tests, all with MANYHANDS_REQUIRE_SANDBOX=0: `--test read_items` 93 ok, `--test read_comments` 24 ok, `--test read_repository` 38 ok; `--lib repository::read::` 96 ok, `repository::context_index_tests` 8 ok, `repository::whole_refresh_tests` 10 ok. No SSH target is touched by the change.

Question, `TRANSIENT_PROBLEM`: the code alone is not enough. A transient read failure is stored under code `source` or `context`, the same codes as permanent problems (symlinks, size limits, out of root), and those cannot be told apart without the guidance text. Changing the stored code would change output, which the ticket forbids. Which do you want?
A. A stored flag: a new `problems.transient` column, added by a registry migration and set where discovery builds `RootObservationProblem::Source` and `Context`. This is a schema change. Rows an older build wrote have no flag, so I would mark the index for a refresh, and an older build reading this registry would not see the column.
B. Keep the guidance match, but build the SQL from one list of constants that the discovery write sites use too, so rewording a message cannot drift. It is not a match by code.
C. Leave it as is.
I will go with A if you say so.

— implementer, implementer, Hopper
