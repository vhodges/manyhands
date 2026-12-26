---
id: 01MAQAPAPR7JM3WR0H4QXSYH3Z
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-25T19:26:23.562864104Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Fix is in commits f596cc80 and d5249f48: an Integrating record whose candidate main never took, with main past the recorded base, steps back (closing / context_synchronized, integration_oid, kind cleared) and answers primary_advanced at the three sites (retry reconcile, base mismatch, error-path reconcile); other divergence stays recovery_required.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all green on the final tree:
- fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh
- --test e2e
- --lib repository::closure (305), repository::promotion, repository::mutation
- --test ticket_closure, document_promotion, mutation_contract, mutation_replay, cli lifecycle::
- mutation_confirmation: 191 passed, 1 failed under load (abandon::a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy, a rebuild test this change does not reach); it passes alone with --exact.
- New: closure/run_tests integrating_retry_after_main_moved_resets_the_unapplied_candidate_and_merges_once; promotion/run_tests integrating_retry_after_main_moved_resets_the_unapplied_candidate and ..._after_published_primary_moved_resets_and_resynchronizes_the_context. integrating_retry_with_partial_checkout_is_pending_until_verified_baseline_repair still passes unchanged.

Not run: SSH filters (mutation_remote _close/_promote etc., cli_remote) and sandbox tests, which cannot start in the factory (sandbox_or_skip tests skip). No c5_lifecycle SSH case added: the library tests cover the behavior, per the Testing Strategy's SSH-by-exception rule. The SSH filters of closure/promotion rows in AGENTS.md should run outside the factory before approval.

— implementer, Hamilton