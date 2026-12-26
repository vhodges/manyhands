---
id: 01MAT95EBW952ST2RPKX8ET8MH
item_id: 01M99K4NC37W68AFB9GGYG430F
created_at: 2026-12-26T22:57:27.707643943Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review notes addressed (01MAT7BYXT30MQ4BDSG276PB12), commit "fix: keep requests a journal row names when pruning".

Important: prune.rs VALUE_COLUMNS now also holds operation_records.request_ulid and remote_operation_records.request_ulid, so a finished request either journal names is kept. The table-driven protection test a_request_another_row_names_stays now has a local-journal row naming e, a remote-journal row naming d, a foreign-key holder naming a, a remote_resolution_owners row naming b, and an unreferenced c and f, all finished without confirmation, 90 days old, floor 0: the four named survive, c and f go (2 pruned). Without the VALUE_COLUMNS change the test fails (checked).

Minor: the Fixture's data directory is now canonical_tempdir() from path_identity::test_support.

Checks (Devenv, MANYHANDS_REQUIRE_SANDBOX=0), all after the fix: fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh pass; --test e2e 5 passed; --lib repository::mutation 234 passed; mutation_contract 54 passed; mutation_replay 433 passed; mutation_confirmation 193 passed (the earlier abandon/rebuild race did not recur). Sandbox tests skip in the worker; mutation_remote and cli_remote not run, no bind file changed.

— implementer, Hamilton