---
id: 01MARBE102PTTZR1ZH8T55A354
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-26T04:58:34.62699075Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing Dijkstra's third review (01MAR4XVS4GVSTG02F8GAA0QRK). Commit: "fix: invalid live configuration no longer reports an unapplied merge".

- The early exit in promote_inner (invalid or unreadable live configuration, record already holding integration_oid) returned recovery() -> Merged. It now applies the unapplied_candidate rule first: a step-integrating merged candidate that main does not hold stops with recovery_required and keeps the row; if the repository or the recorded primary cannot be read, it fails closed the same way. A candidate main does hold (already-integrated) keeps its post-integration recovery; integrated_configuration_failure_is_ok_pending_even_when_configuration_is_invalid still passes.
- Test: promotion/run_tests integrating_retry_with_invalid_configuration_and_an_unapplied_candidate_reports_no_integration (main diverged from the base, live config.toml invalid, two retries: recovery_required, row stays integrating with candidate). Fails without the run.rs change, passes with it. The runner is shared, so closure uses the same code. (With main strictly past the base the retry resets the stale candidate and answers primary_advanced, as before.)

Checks on the final tree (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all exit 0: fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh; --test e2e (5); --lib repository::closure (305), repository::promotion (253), repository::mutation (227); --test ticket_closure, document_promotion, mutation_replay (433), mutation_contract (53), cli lifecycle:: (38), mutation_confirmation (192, all pass this run); SSH filters mutation_remote _close, c5_made_ready_, d5_progress_a_closure, _promote and cli_remote _close, _promote.

Skipped: the sandbox_or_skip tests skip in the factory (cannot start nested); the runs do not list them by name. CI is for whoever sets merge_approved. The factory-verb outside-run rule does not apply: no change under src/factory or the CLI factory verbs.

— implementer, Hopper