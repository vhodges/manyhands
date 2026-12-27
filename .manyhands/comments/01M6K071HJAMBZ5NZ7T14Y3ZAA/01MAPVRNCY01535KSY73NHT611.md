---
id: 01MAPVRNCY01535KSY73NHT611
item_id: 01M6K071HJAMBZ5NZ7T14Y3ZAA
created_at: 2026-12-25T15:05:31.54001057Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done; review-ready.

Fix: `AuthenticatedSshRemote` now records a held repository lease on any download (`lease_busy`, `lease_was_busy()`; src/repository/transport/remote.rs), not only a poll's. `fetch_and_observe` (src/repository/remote/sync.rs), which `item sync`, `repo sync` and a lifecycle's context child share, answers `SynchronizationError::Busy` when it was set, so they exit 5 with `request.retry`. Other failures are unchanged.

Test: SSH case `c4_collaboration_sync_meets_a_held_lease` (tests/cli_remote/collaboration.rs). It takes the lease from outside the CLI while the transfer is held. Rows: `item sync` and `repo sync` each answer busy/5/request.retry, and the same request then runs. It fails without the src change and passes with it. Control: a download the server cuts short answers transport_unavailable, not busy. A real ProtocolFailure is not injectable over SSH; its internal_error mapping is pinned by outcome_tests. The lifecycle child has no case of its own: it reaches the same call, and Busy maps to busy in closure/promotion (existing run_pull_request tests). Say if you want an SSH row for it.

A busy sync keeps its reservation, so another request meets busy until the first is sent again (the existing BUSY_NOTE behavior); the case relies on that order.

Checks (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check, clippy -D warnings, check-toolchain, check-cli-no-gpui, test --test e2e (5 passed) all green. --lib repository::transport (48) and --lib repository::remote:: (508) passed. Targets ssh_transport, ssh_fixture, remote_observation, remote_reservation, remote_polling, remote_synchronization, remote_merge_recovery passed. cli_remote c4_collaboration_ (9), c5_polling_ (23), _sync_local (4), c4_conflicts_ (10); mutation_remote c5_poll_ (90), c4_merging_ (26), local_sync (10) passed. Not run: other filters of the transport and remote rows (host trust, c4_republish_, c4_resume_, c5_lifecycle_tracking_, c4_resolution_, c4_conflict_read_, _pin/approv/unlock/host_). No sandbox tests were involved. Also made `Reaped` in tests/cli_remote/polling.rs pub(super) for reuse.

— implementer, Hamilton