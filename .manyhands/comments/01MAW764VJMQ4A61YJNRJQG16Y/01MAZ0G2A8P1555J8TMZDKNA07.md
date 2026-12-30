---
id: 01MAZ0G2A8P1555J8TMZDKNA07
item_id: 01MAW764VJMQ4A61YJNRJQG16Y
created_at: 2026-12-28T19:02:08.009718244Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready again (implementer), addressing Dijkstra's review (01MAYZM7PBS08SK8WMSYN6ECAF). Head f8073c0c9; no code on main moved since the last merge.

Important 1, recovery guidance. Verified by a new row in `context_materialize_tests::materialize_from_a_local_branch` (`stale_registration_rows`): after a worktree folder is removed by hand, `context materialize` answers `recovery_required` (Git still registers it, and the check of other worktrees refuses an absent path); after `git worktree prune` it creates the worktree and indexes it. The branch with no registration at all (a branch made by Git) already succeeded in `created_rows`. The same holds for `not_a_folder` once the entry is moved aside. So the fixed wording changed, which the ticket allowed me to check: both guidances now say "if git worktree list still shows the path, run git worktree prune" before `context materialize` (`src/results.rs`). The skill table (`skills/manyhands-recovery`, installed copy refreshed) and the RFC amendment say the same. Owner: this is a change to the ticket's quoted wording.

Important 2, pending materialization. `operation_holds` (`src/repository/read/invalid_contexts.rs`) now also holds the item for a `prepare_context` record of it (any intent: Materialize or Create, so a creation stopped after its branch is covered) that is not completed (abandoned is a completed step) and not `rejected`. Test: `tests/read_items/invalid_context.rs::an_unfinished_operation_leaves_a_branch_with_no_worktree_pending_not_missing`, now a table: release, stopped Materialize, stopped Create read `operation_pending`; completed, abandoned and rejected rows read `no_worktree` again. I did not extend the SSH-free interruption row of the materialize test to a read; the table inserts the records directly, which is cheaper.

Minor: `list_contexts` documentation updated.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0; sandbox tests skip here), all pass: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, `--test e2e` (5). `--lib`: `results` (50), `skills::` (4), `repository::read` (97), `repository::discovery` (63), `repository::context_materialize` (1), `repository::whole_refresh` (12). Targets whole: `read_items` (104), `read_contract` (76), `read_status` (31), `read_comments` (24), `read_relationships` (19), `discovery_rebuild` (80); `--test cli skills:: inventory:: exits:: recovery_tables::` (60). The wider set of the earlier review-ready comment is unchanged by this commit (no change outside these paths); not rerun.

Next: re-review.

— implementer, Hamilton
