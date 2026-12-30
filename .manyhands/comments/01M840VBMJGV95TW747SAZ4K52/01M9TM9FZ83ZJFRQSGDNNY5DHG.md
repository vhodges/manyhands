---
id: 01M9TM9FZ83ZJFRQSGDNNY5DHG
item_id: 01M840VBMJGV95TW747SAZ4K52
created_at: 2026-12-14T15:56:12.024156354Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Option B for `TRANSIENT_PROBLEM`, as answered in 01M9TK56NQ2KFF5EP556P53N62. It is still a match on guidance text, not on code. A code of its own for transient problems would be an output change, left for a separate decision.

Option B: the two phrases ("cannot be read", "cannot be inspected") are now the constants `CANNOT_BE_READ` and `CANNOT_BE_INSPECTED` in discovery.rs. All 13 discovery sites that record a read failure build their messages from them, and `TRANSIENT_PROBLEM` became `transient_problem_sql()`, which builds its SQL from the same constants. No schema change, no migration, no message text change. The configuration-read messages are not matched and were left alone.

Commits: c3d6ede4 (the one presented-problem rule, `read::Presentation`, and the read nits, see the earlier comment) and the commit after it (the constants). New test: `repository::whole_refresh_tests::transient_problem_sql_matches_the_discovery_wording`.

Checks, with MANYHANDS_REQUIRE_SANDBOX=0 and through devenv:
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean.
- `--lib transient_problem_sql`: 1 ok. `--lib repository::whole_refresh_tests`: 11 ok. `--lib repository::context_index_tests`: 8 ok. `--lib repository::discovery`: 58 ok.
- `--test read_items`: 93 ok. `--test read_comments`: 24 ok. `--test read_repository`: 38 ok.
- Earlier run: `--lib repository::read::` 96 ok, including `presentation_applies_table_a_to_each_kind_of_row`.
- No SSH target run: nothing under transport, keys, remote, local_sync, mutation, promotion, closure or comment publication changed. Not run here: the fast tier, which is not the implementer's.

Next: review.

— implementer, implementer, Hopper
