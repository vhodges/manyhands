---
id: 01MAQ3HCVK58ZPVFVSG0RD8N8Y
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-25T17:21:21.543645799Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: merge of main at fa3b51b3. Status is already implementing.

Plan:
1. Storage: `reset_integration_after_primary_advance` (shared lifecycle_record): integrating -> closing (closure checkpoint written; base kept as the CHECK requires, resume replaces it) or context_synchronized; clears integration_oid/kind. Refuses with a primary child.
2. Runner (promotion/run.rs): `reset_stale_integration` at the three false-outcome sites (retry reconcile, base mismatch after prepare, error-path reconcile in run_observed): only when kind is merged, main does not contain the candidate and main (or the fresh base) is strictly past the recorded base; then answer primary_advanced. Other divergence stays recovery_required.
3. Tests: closure/run_tests.rs and promotion/run_tests.rs (cancel at Integrating, commit on main, retry -> primary_advanced, row reset, next retry finishes with one merge); a c5_lifecycle local-only case; recheck integrating_retry_with_partial_checkout_is_pending_until_verified_baseline_repair.
4. Check at review-ready: static gates, e2e, --lib repository::closure / promotion / mutation, the area targets, and SSH case filters by AGENTS.md's table (sandbox tests skip in the factory).

— implementer, Hamilton