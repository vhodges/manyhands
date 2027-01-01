---
id: 01MAT7142A24RYW90X9RBKAXYC
item_id: 01M99K4NC37W68AFB9GGYG430F
created_at: 2026-12-26T22:20:05.906010005Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Retention as the owner approved: a finished request record goes when it is older than 30 days and outside the newest 1000 finished records of its scope_key; the pass runs inside the transaction that finishes a request, at most once an hour (the last pass is the one row of the new table `request_prune_state`); the confirmations a pruned request accepted go with it; operation rows cascade. A record is kept while another row names it (non-cascading foreign keys into request_records, found from the schema, plus remote_resolution_owners, local_context_sync_resolutions, repository_setups and poll_retirement_targets, which hold the ID without a key) and while its confirmation is unexpired or unaccepted. The pass is one savepoint and never fails the request that triggered it. Code: src/repository/mutation/prune.rs, one call in records.rs `finish_request`. A request ID retried after its record is pruned is a new request, as for any unknown ID.

Checks, all through Devenv with MANYHANDS_REQUIRE_SANDBOX=0:
- fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: pass.
- `--test e2e`: 5 passed.
- `--lib repository::mutation`: 234 passed (includes the 6 new prune tests).
- `--test mutation_contract`: 54 passed.
- `--test mutation_replay`: 433 passed, after the commit that adds request_prune_state to its expected table lists (tests/mutation_replay.rs, tests/mutation_replay/keys.rs); the first run failed 5 tests for that reason alone.
- `--test mutation_confirmation`: 192 passed, 1 failed in the whole-target run: abandon::a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy, a race between an index rebuild and a second thread (the recovery actions lacked "operation.show"). It passed alone on rerun by exact name, and the change touches nothing it reads; a reviewer may want to rerun it.
- Sandbox tests (sandbox_or_skip) skip in the worker; none of the touched modules need them. mutation_remote and cli_remote are not run: no bind file changed.

Not done, out of scope: no retention setting or maintenance verb (the owner chose the in-transaction pass); finished request rows with no confirmation and a pending journal row for an operation they list are not specially protected, because a finished record is no operation owner (records.rs `operation_holder`).

— implementer, Hamilton