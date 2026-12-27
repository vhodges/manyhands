---
slug: vh-q7sk2
queue: implementation
priority: 5
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-27T14:42:29Z
id: 01MAVX40TPJMJYN3J92FJ365G7
title: Five tests still expect behaviour that vh-vsfbp, vh-6k4q6 and vh-0r6wv changed (nightly 2026-12-27)
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The nightly Regression run on main b90bf583 (run 52104471690, 2026-12-27) failed on 6 tests of 9,113. Five are tests that three tickets merged since the previous nightly did not update after an intended change; this ticket fixes those. The sixth is a product regression, filed as vh-zm5qc. None is flaky: each fails every time. Each ticket broke a target outside its area's row in AGENTS.md's test table, so none of them showed before the nightly. Nothing on main after b90bf583 fixes any of them.

**vh-vsfbp** (01M6W5HFES1K2PPFB3NQ64B5TE, merged e32d146fe). `offering_holder` in src/repository/mutation/outcome.rs (9e98dcb15, b7d85f1e8): a `busy` answer caused by another operation's reservation now also offers `operation.show` of the holder, and `request.cancel` of its request when there is one. Bisected locally: both tests pass at b5f6ff78f and fail at e32d146fe (vh-cvej3 is not the cause).

- `manyhands::mutation_remote c5_poll_once_busy` (tests/mutation_remote/c5_poll.rs:2194): actions `[RequestRetry, OperationShow]`, expected `[RequestRetry]`. It then compares the golden `poll_once_busy` (c5_poll.rs:2197, tests/fixtures/mutation_v1/poll_once_busy.json), which needs the new `operation.show` entry too, with the holder's operation ID normalized the way the golden support normalizes IDs.
- `manyhands::mutation_remote c5_poll_once_busy_beside_a_lifecycle_child` (c5_poll.rs:2790): actions `[RequestRetry, OperationShow, RequestCancel]`, expected `[RequestRetry]`.
- `cli_remote`'s own `poll_once_busy` golden (tests/cli_remote/polling.rs:1156) passed in the nightly: leave it unless it fails.

**vh-6k4q6** (01M5E6DYJ6GN7DMW4424TH3V78). A wrong passphrase for a protected key now answers `unlock_failed` (a3e7d6301), which was that ticket's purpose.

- `manyhands::comment_publication wrong_passphrase_stays_saved`: `authentication_failure(2)` at tests/comment_publication.rs:2426 still expects `SshTransportErrorKind::TransportUnavailable` and gets `UnlockFailed`.

**vh-0r6wv** (01M99K4NC37W68AFB9GGYG430F, 3d91c5efd). A new table, `request_prune_state`: a prune pass runs in the transaction that finishes a request, at most once an hour, and records `pruned_at`. The ticket updated mutation_replay's schema checks but not these two.

- `manyhands::repository_enablement registry_creates_repository_and_discovery_metadata_schema` (tests/repository_enablement.rs, the expected table list): lacks `request_prune_state`. vh-cvej3 made the same edit there for `registry_installation`.
- Library `repository::context_retirement::execution_tests::mutation_tests::retirement_batch_original_handoff_and_crash_table_never_restarts_cleanup` (src/repository/context_retirement/mutation_tests.rs:1570-1574): the registry images before and after the retry differ only in `request_prune_state` (no row before; one after, since in the `copy_lost_host_verify` case the retry finishes the request and runs the database's first prune pass). The many "simulated ..." panics in its output are intended. The assertion says "no refresh, remote work, child, nonce or prune", so prefer seeding a recent `pruned_at` before the retry (no pass is due, and the claim stays true) over removing the table from both images; say which you chose.

Wanted: the five tests pass with no product change. Run each by exact name, then the area's own tests for the changed test files as AGENTS.md says (for tests/mutation_remote/c5_poll.rs, the `c5_poll_` case filter).

Filed with the owner's go-ahead on 2026-12-27, from the nightly's diagnosis.