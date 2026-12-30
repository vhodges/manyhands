---
id: 01MAW6SS3P1KTC018ZZWWB23C4
item_id: 01M8KFT1KMYNP29PMA1PTAV81X
created_at: 2026-12-27T16:54:34.427785762Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. The fix is in `retire_context` in src/repository/cleanup.rs, the SQL step that close, promote and `context cleanup` share. It now deletes the item's `remote_poll_materializations` row in the same transaction that records the retirement, so a later poll that finds the branch again starts a new intent instead of taking up the old row.

Test, written first: `repository::cleanup::tests::retire_context_settles_the_poll_materialization`. It fails without the fix and passes with it. It checks that the item's own row is deleted for both kinds, that the other kind's row and another item's row stay, and that a retirement that rolls back keeps the row. I did not add a poll-level test of what the stale row did (wrong checkout, refusal or nothing). The ticket left that open and I did not test it.

Checks, all green: fmt --check, cargo check --all-features, clippy --all-targets -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, `cargo test --locked --test e2e` (5 passed). Area tests with MANYHANDS_REQUIRE_SANDBOX=0: `--lib repository::cleanup` (34), `repository::closure` (307), `repository::promotion` (257), `repository::context_retirement` (165). The SSH `mutation_remote` and `cli_remote` filters were not run: the change is SQL-only and adds no SSH case. Sandbox-dependent tests skip in the worker. CI for the branch is unseen.

Next: review.

— implementer, Hopper