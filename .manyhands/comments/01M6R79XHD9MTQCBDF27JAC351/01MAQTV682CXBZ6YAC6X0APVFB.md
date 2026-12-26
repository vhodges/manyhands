---
id: 01MAQTV682CXBZ6YAC6X0APVFB
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-26T00:08:51.6825711Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing Dijkstra's review (changes_requested). Commits: the fix and its fmt follow-up on top of 37c423b7.

Notes addressed:

1. Unapplied candidates no longer become post-integration outcomes. New `unapplied_candidate` in promotion/run.rs (step integrating, kind merged, main neither equals nor descends from `integration_oid`). At the three sites (error-path reconcile in run_observed, the RecoveryRequired reconcile in promote_inner, the base-mismatch branch) a candidate that is not stale-resettable now stops with `recovery_required` and keeps the row, instead of `Ok(recovery(..))` -> `PromotionIntegration::Merged`. Verified-reachable candidates still give their outcome.

2. Tests: `integrating_retry_with_partial_checkout_is_pending_until_verified_baseline_repair` now expects RecoveryRequired and the row kept at integrating with its candidate; new `integrating_retry_with_main_diverged_from_the_base_stops_without_reporting_integration` (two retries, row unchanged). Public boundary, local-only (no SSH): `tests/cli/lifecycle.rs` `a_retry_after_main_moved_past_an_unapplied_merge_reports_no_integration`, a ticket close stopped at BeforeIntegrationRef, then main moved: descendant main -> retry ok, reported commit_oid is on main; diverged main -> recovery_required with effects.integration not_requested, no commit_oid, data.integration null, main untouched.

3. Evidence below, including the SSH filters.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all green on the final tree: fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh; --test e2e (5); --lib repository::closure, repository::promotion, repository::mutation (227); --test ticket_closure, document_promotion, mutation_replay, mutation_contract (53), cli lifecycle:: (38).

SSH filters, all passed: mutation_remote `_close` (178), `c5_made_ready_` (27), `d5_progress_a_closure` (1), `_promote` (143); cli_remote `_close` (40), `_promote` (20).

Sandbox tests (`sandbox_or_skip`) skip in the factory; I did not list them by name. Not run: mutation_confirmation, read_* targets (this change does not reach them; the earlier run's flaky rebuild test is unrelated). CI run is for whoever sets merge_approved.

Next: review.

— implementer, Hopper