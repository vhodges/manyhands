---
id: 01MB00BCMEH9TS5E5FATWY6Q43
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-29T04:18:49.300065497Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. All steps of the plan are on the branch (library give-up, parents, naming, CLI verb `conflict abandon`, RFC and skills, desktop, one SSH case `c4_conflict_abandon_`).

Fixes made while running the checks (committed):
- `remote_conflict_written_paths` stored plain paths, which the recovery privacy scan of `remote_merge_recovery` rejects; it now keeps a blake3 digest of each path (`path_digest`), as `remote_resolution_paths` does.
- A `busy` from the item-sync refusal beside a pending merge now names the conflict as blocker too (`bind/sync.rs`).
- Changed answers (conflict-held `busy` and the updating poll's `recovery_required` now offer `operation.show`, `conflict.show`, `conflict.abandon`; the `busy` data is the blocker): `c4_merging_new_sync_while_a_conflict_is_pending`, `c4_comment_another_item_s_conflict`, `c5_poll_once_conflict_pending`, the `results_tests` registries (recovery actions 15, failure code `conflict_pending`), and the root help goldens.

Checks (through Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`; the sandbox tests skip here, so this ticket's `src/factory/` is untouched but the real-sandbox tests are not exercised):
- Static gates: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, desktop release clippy: all pass.
- `--test e2e`: 5 pass.
- Lib: `repository::remote::` 540, `repository::mutation` 237, `repository::read` 97, `repository::promotion` 260, `repository::closure` 310, `repository::path_identity` 12, `skills::`, `results::` 50, `factory::workflow_tests`, `factory::agent_tests`, `giving_up_a_pending_conflict_by_state`: pass. `--bin manyhands-cli` 418 pass, 1 fail (`interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window`, a PTY test) and then passes alone.
- Targets: `cli` 561, `mutation_contract` 54, `read_contract` 76, `mutation_confirmation` 193, `read_status`, `read_comments`, `mutation_relationships`, `remote_synchronization` 70, `remote_merge_recovery` 29, `remote_polling` 88, `remote_observation` 15, `ticket_closure` 77, `document_promotion` 78, `comment_publication` 41: pass.
- `mutation_remote` filters: `c4_conflict_` 26, `c4_resolution_` 41, `c4_merging_` 26, `c4_comment_` 36, `c5_` (all but `c5_poll_once_conflict_pending`, fixed and rerun alone: pass), `retirement_` 106, `_close` 178, `_promote` 143. `cli_remote`: `c4_conflicts_`, `c5_polling_`, `_close`, `_promote`, `c4_collaboration_`, `c4_exits_`: pass.
- Desktop: `--bin manyhands desktop::` 2122 pass, 2 fail: `view::create::tests::a_new_item_read_then_missing_shows_not_found` and `view::editing_privacy_tests::sentinels_reach_no_surface_through_create_move_and_repair`. Both fail the same way on a clean main (e4940ad20) in this worker, so they are not from this change.

Not run: whole `mutation_remote`/`cli_remote` (case filters only, per AGENTS.md); the regression suite; CI (the dispatcher publishes after review_ready). Please run `src/bin/manyhands-cli/` factory/agent/queue tests outside the factory if wanted; none of those verbs changed.

Next: review.

— implementer, Hopper