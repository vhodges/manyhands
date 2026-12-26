---
id: 01MAS7QVQ01FVHADYJ4SZ1KQ46
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T13:13:23.172366947Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addresses Dijkstra's review (01MAS2N5Y81RFM50NT3CEHFWZ0): the retained-operation outcome, with the reservation released.

Change (commit "fix: interrupt a synchronization stopped by an error that repeats…"):
- `synchronize_remote_observed_inner` (src/repository/remote/sync.rs) now wraps the body. When a non-child synchronization stops with the traversal bound's `InvalidPath`, it calls the new `interrupt_stopped_synchronization` (src/repository/remote/reservation.rs). That sets the row's phase to `interrupted` (only for this process's row, holding the reservation, past its first checkpoint). The checkpoint, evidence and owed reconciliation are kept, so the local merge stays.
- Effect: the operation no longer holds the reservation (other items can publish). The operation list shows it with next action `resume` (`remote_standing`: a stopped synchronization is listed with Resume; a reservation holder had none). The same request with `restart` takes it up again once the worktree is fixed. The answer is the bound's own `invalid_path` (from the earlier commit on this branch), not `recovery_required`.
- Limit: the CLI answer carries the code `invalid_path` and not the bound's message text (outcome.rs maps a Repository error to its code); I did not widen the answer contract. The operation list's `resume` action is what says what to run.

Tests (new, library, no SSH):
- `repository::remote::sync::tests::a_resumed_synchronization_whose_worktree_always_fails_is_interrupted_not_held`: a context synchronization reserved through `local_fast_forwarded`, its worktree then past the bound; `synchronize_remote` with restart, twice, answers `InvalidPath` both times, and each time the row is `interrupted` at `local_fast_forwarded` and `active_remote_operation` is none.
- `repository::remote::reservation::tests::a_synchronization_stopped_by_a_repeating_error_releases_the_reservation_and_restarts`: interrupt is a no-op before a checkpoint and for another process's row; afterwards evidence is kept, nothing holds the reservation, and `restart_remote_synchronization` reserves the same operation again.
- Not covered: a full retry to completion after repair (needs the transport; the SSH cases below do not drive this path).

Checks (all through devenv, MANYHANDS_REQUIRE_SANDBOX=0):
- `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: pass.
- `cargo test --locked --test e2e`: 5 passed.
- `--lib repository::remote::`: 512 passed.
- Targets (the SSH harness did run here, none skipped): `remote_reservation` 13 passed; `remote_synchronization` 70, `remote_merge_recovery` 29, `remote_observation` 15, `remote_polling` 88 SSH cases passed.
- `mutation_remote` filters `c5_poll_` 26, `c4_merging_` 26, `c4_republish_` 14, `c5_lifecycle_tracking_` 90 passed; `cli_remote` `c5_polling_` 23 passed.
- FAILED: `mutation_remote c4_resume_` — case `c4_resume_local_context_sync` (expected `UnsupportedConflict`/`ExternalRepair`, got `CanonicalConflict`/`Resolve`). It fails the same way alone, and also in a detached worktree of `main`, so it is not from this change; it is a local-context-sync case this change does not reach. The other `c4_resume_` cases passed. Someone should check it on CI.

— implementer, Hopper