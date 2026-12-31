---
id: 01MB4D2GQH98AZNA17GJJ5KBJ2
item_id: 01M6K0600RYRT2KXG632QY1P39
created_at: 2026-12-30T21:18:15.773919923Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Option A applied (owner comment 01MB3YJRHWD1J1HZF4VSQ2NWJJ): the product is unchanged, and the rows that modelled "a context with no tracking record" now delete the context's tracking ref after the publication, as a cache loss would.

Changes since the pause:
- `c5_lifecycle_cache_loss_remote_gone_{close,promote}` (tests/mutation_remote/c5_lifecycle.rs), `contained_closed_cleanup_after_cache_loss_remote_gone` (tests/ticket_closure/journeys.rs) and `f7_cache_loss_new_confirmed_cleanup_earns_retirement` (tests/document_promotion/exits.rs) delete the stale tracking ref (found by the "changed answer" search; same cause).
- `a_pushing_sync_uses_four_connections_and_a_merging_one_five` (tests/remote_synchronization.rs): a context's first publication now makes 5 connections (the exact fetch that makes its tracking ref); later syncs of that item stay at 4 and 5. The RFC's "Remote calls" paragraph (docs/RFC/git-workflow-and-conflict-recovery.md) says so. This is a cost the ticket's expected behavior implies; flagging it for the reviewer.
- Library, `item sync`, lease, concurrent-fetch and promote-then-close rows are in src/repository/remote/tracking_tests.rs (earlier commits).

Checks run (MANYHANDS_REQUIRE_SANDBOX=0, all green on the final tree unless noted; SSH rows ran on the SSH harness):
- Static: cargo fmt --check, cargo check --all-features --locked, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh. e2e: 5 passed (run before the last test-only commits).
- Unit: `--lib repository::remote::` 549 passed; `--lib repository::transport` 54 passed; `--lib repository::closure` 310 passed; `--lib repository::promotion` 260 passed.
- Targets: ssh_transport 124, ssh_fixture 35, remote_observation 15, remote_polling 88, remote_merge_recovery 29, remote_reservation 13, remote_synchronization (69 passed and the one connection-count row, rerun alone and passing after the fix), ticket_closure (76 passed, the one cache-loss journey rerun passing after the fix), document_promotion (77 passed, the f7_ rows rerun passing after the fix), comment_publication 41, mutation_bridges 168, `cli lifecycle::` 38.
- mutation_remote by filter: c5_poll_ 90, c4_merging_ 26, c4_republish_ 26, c4_resume_ 17, c5_lifecycle_tracking_ 14 (the four decision 29 guard rows), c5_lifecycle_cache_loss_ 7, _pin 11, host_ 22 (approv and unlock also run, green). cli_remote: c5_polling_ 23, observ 12, approv 7, replac 4, unlock 12, _close 40, _promote 20, remote_history_repair_journey 1.
- Not run: other mutation_remote cases outside these filters (nightly), the real-sandbox tests (skip in the worker). The ticket does not touch src/factory/ or the CLI's factory verbs.
- No branch CI run is visible from here.

Next: reviewer.

— implementer, Hopper
