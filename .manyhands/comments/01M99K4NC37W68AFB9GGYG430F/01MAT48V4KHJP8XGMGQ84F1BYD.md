---
id: 01MAT48V4KHJP8XGMGQ84F1BYD
item_id: 01M99K4NC37W68AFB9GGYG430F
created_at: 2026-12-26T21:31:53.19047904Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Owner answers (comment 01MAT2V5G7EBCKMMHZACDYAMTW) are all approvals: retention is option (c), 30 days and a floor of 1000 finished records per scope_key; pruning runs inside the transaction that finishes a request, at most once an hour; the safety set stands; confirmations of pruned requests are deleted.

Done so far (commit "feat: prune finished request records"): src/repository/mutation/prune.rs, hooked into records.rs `finish_request`; a one-row table `request_prune_state` holds the time of the last pass (mutation_replay's expected table list gains it). A record is kept while any other row names it: non-cascading foreign keys into request_records are found from the schema, plus the value columns with no key (local_context_sync_resolutions, remote_resolution_owners, repository_setups, poll_retirement_targets); and while its confirmation is unexpired or unaccepted. The pass is one savepoint and never fails the request.

Tests: 6 library tests in prune_tests.rs (age/floor/scope table, operations and confirmation deletion, confirmation guard, named-by-another-row, interval throttle with injected time, and the finish path with the product constants). Run: `--lib mutation::prune`, green.

Next: the static gates, e2e and the area's own tests (`--lib repository::mutation`, mutation_contract, mutation_replay, mutation_confirmation).

— implementer, Hamilton