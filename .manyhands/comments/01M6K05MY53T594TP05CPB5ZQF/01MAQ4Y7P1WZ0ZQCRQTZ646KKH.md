---
id: 01MAQ4Y7P1WZ0ZQCRQTZ646KKH
item_id: 01M6K05MY53T594TP05CPB5ZQF
created_at: 2026-12-25T17:45:51.317875929Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented (commit "fix: an add/add of one canonical item is a canonical conflict…").

Change
- `integration/validate.rs` classify_conflict_entry: no ancestor with both sides present (add/add) no longer reads as Delete; it goes through the same path/mode/UTF-8/canonical/identity/closure checks as any three-sided entry. Modify/delete, binary, executable, other-item identity and differing closures stay external.
- `integration/resolution.rs` stage_result: skips stage 1 removal when absent (it errored, so resolve-local failed with ambiguous_backend after the write).
- Docs: docs/RFC/cli-contract.md and git-workflow-and-conflict-recovery.md no longer say an add/add is external-only/reads `delete`.
- The classifier is shared with remote sync, so a remote add/add of one canonical item is now eligible there too.

Tests (new, `local_sync::conflict_tests`): `canonical_add_add_resolves_and_the_external_only_cases_stay_external` (document, ticket, closure on local only / incoming only / both same -> resolve to Complete with base absent; different closures refused by the sync's closure check; binary side and other identity external) and `add_add_resolution_cannot_drop_a_sides_closure`.

Checks, all pass (MANYHANDS_REQUIRE_SANDBOX=0): fmt, clippy -D warnings all-features, check-toolchain, check-cli-no-gpui; `--test e2e`; `--lib repository::local_sync` (169), `repository::integration`, `repository::remote::` (508); `--test remote_synchronization` (70 SSH), `remote_merge_recovery` (29 SSH); mutation_remote filters `local_sync`, `c4_merging_`; cli_remote `_sync_local`, `_resolve_local`, `_close`, `_promote`, `c4_conflicts_`; `--test cli` inventory::, exits::, recovery_tables::; `--lib factory::workflow_tests`, `factory::agent_tests`; `--bin manyhands-cli` 413 pass, 1 PTY test (interrupt::a_quit_in_the_login_window...) failed under load and passed alone. Not run: `cargo check` separately (clippy covers it), real-sandbox tests skip in the worker.

Proposed follow-up (not done): CLI note EXTERNAL_REPAIR_NOTE (human_lifecycle.rs) still says an add/add is external; still true for non-canonical add/add, but its comment cites decision 30 and could be reworded.

— implementer, Hopper