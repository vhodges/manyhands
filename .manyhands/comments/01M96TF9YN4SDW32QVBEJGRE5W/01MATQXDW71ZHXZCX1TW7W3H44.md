---
id: 01MATQXDW71ZHXZCX1TW7W3H44
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-27T03:15:10.859320541Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addresses Dijkstra's third review (01MATNEQXBAEKFKCWWY0MVPMMA): recovery to completion is now proved. Commit 91f372e70, test only; no product code changed since the last comment.

New library test `repository::remote::sync::tests::a_stop_after_a_local_merge_by_a_repeating_check::is_interrupted_with_its_merge_and_completes_once_repaired`, over the publication seam's world (RemoteWorld: a real bare remote, no SSH, no synthetic evidence). It publishes a ticket, then diverges the ticket's branch (a peer pushes a commit, the context commits its own), so the context synchronization makes a REAL merge commit. An observer takes the worktree past the traversal bound at the BeforePush safe point, after the merge. It asserts: the request is answered `InvalidPath`; the context head is the two-parent merge and is not on the remote; the operation row is `interrupted` and nothing holds the reservation; `list_operations` shows next action Resume and a failure detail. Then the worktree is repaired and the SAME operation id is sent with restart: it answers `Published` with the merge's OID, the bare remote and the clone both hold it, the row is no longer interrupted and no reservation is held. The earlier synthetic-evidence test stays as the two-failed-restarts case.

Checks (all through devenv, MANYHANDS_REQUIRE_SANDBOX=0), on this commit:
- Static: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, desktop release lint `cargo clippy --locked --features desktop --bin manyhands -- -D warnings`: all exit 0.
- `--test e2e`: 5 passed.
- Unit: `--lib repository::remote::` 518 passed; `--lib repository::tests` 25; `--lib repository::blocker` 3; `--lib repository::read` 97, all passed.
- Targets, all passed: `local_authoring` 149, `mutation_relationships` 28, `read_boundary` 20, `read_comments` 24, `read_contract` 75, `read_credentials` 25, `read_items` 96, `read_relationships` 19, `read_repository` 38, `read_status` 31, `mutation_contract` 54, `remote_reservation` 13, `cli` 560.
- Not rerun on this commit, since only a test changed after them and the product code is as they ran it (previous comment 01MAST2AFV18HH6HCMSWTG1PV9): SSH targets `remote_polling`, `remote_synchronization`, `remote_merge_recovery`, `remote_observation`, and `mutation_remote`/`cli_remote` filters (`c5_poll_`, `c4_merging_`, `c4_republish_`, `c5_lifecycle_tracking_`, `c4_resume_`, `c5_polling_`, `interruption`): all passed there.
- Outside the factory, please: the `--bin manyhands-cli` SIGQUIT test `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window` (failed alone here; I did not reproduce it on main) and `--bin manyhands scheduler::` (5 failures that also fail on main, per the earlier comment). No sandbox test was skipped in the runs above. Branch CI is for whoever sets merge_approved.

Out of scope, proposed follow-up: the CLI's mutation answer still carries only the code `invalid_path`; the detail is read from `operation list`/`operation show`.

— implementer, Hamilton