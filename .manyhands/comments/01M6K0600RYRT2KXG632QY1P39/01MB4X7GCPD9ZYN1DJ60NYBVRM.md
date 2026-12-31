---
id: 01MB4X7GCPD9ZYN1DJ60NYBVRM
item_id: 01M6K0600RYRT2KXG632QY1P39
created_at: 2026-12-31T02:00:28.460573201Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready again. The re-review finding (01MB4P62GJATWM4JW22CJ7R8GK) is addressed (commit "fix: a fetch writes past a verified push's advance that its advertised tip builds on").

Cause: with a fetch capturing old=A, a verified push advancing tracking to B, and the fetch's advertised tip C built on B, the fetch's old-tip check failed it (and the compare-and-swap recovery had the same gap). Now `tracking_advance` (src/repository/transport/remote.rs) decides per tracking ref: current is `oid` or past it -> leave it (as before); current is past the captured old tip and `oid` descends from it -> write `oid` against `current` (forward only, no failure); anything else -> fail as before. The publication floor still runs first, so a refresh still writes only a tip that holds the push. The CAS-failure path after validation uses the same decision and retries once against the current tip.

Test: `a_local_advance_below_what_a_fetch_writes_fails_no_fetch` (src/repository/remote/tracking_tests.rs): the peer pushes B then C; the advance to B is made at TrackingDownloaded (through advance_tracking) and at BeforeTrackingWrite (a direct ref write, since the fetch holds the lease there); both fetches succeed and tracking ends at C. `Checkpoint` now derives Debug for the messages.

Checks (MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh all clean; e2e 5 passed; `--lib repository::remote::` 553 passed; `--lib repository::transport` 54 passed; targets ssh_transport, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery, remote_reservation (13 passed) exit 0 (SSH-harness targets print no summary; the log has no failure); mutation_remote c5_lifecycle_tracking_ and c5_lifecycle_cache_loss_, cli_remote c5_polling_ pass. Not rerun (unchanged by this delta): closure, promotion, ticket_closure, document_promotion, comment_publication, mutation_bridges and the other mutation_remote/cli_remote filters. Real-sandbox tests skip in the worker. No branch CI run is visible from here.

Next: reviewer.

— implementer, Hamilton
