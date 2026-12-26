---
id: 01MARXBQR1V3AAVKGRHW348JB8
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-26T10:11:53.771902878Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing Dijkstra's fifth review (01MARP0NBG3K5EKYG6YZEYYZJD). Commit: "fix: an unreadable recorded primary fails closed at the early recovery exit".

The early exit in promote_inner (run.rs, the bound_primary match, valid live configuration) returned recovery() -> Merged when recorded_primary failed for a record holding integration_oid. It now returns recovery_required (row kept) for an Integrating/Merged record, as the other exits do; other records keep their recovery outcome, so already-integrated records are unchanged.

Test: promotion/run_tests integrating_retry_with_unreadable_recorded_configuration_reports_no_integration now runs with the base's config blob removed under both an invalid and a valid live configuration (two retries each: recovery_required, row stays integrating with its candidate). Verified it fails without the run.rs change and passes with it. The runner is shared, so closure uses the same code.

Checks on the final tree (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all exit 0: fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh; --test e2e; --lib repository::closure, repository::promotion (254), repository::mutation; --test ticket_closure, document_promotion, mutation_replay, mutation_contract, cli lifecycle::, mutation_confirmation. SSH filters: mutation_remote _close, c5_made_ready_, d5_progress_a_closure, _promote; cli_remote _close, _promote.

Skipped: the sandbox_or_skip tests skip in the factory (the sandbox cannot start nested); the harness prints no names for them, so I cannot list them. CI is for whoever sets merge_approved. No change under src/factory or the CLI factory verbs.

— implementer, Hamilton