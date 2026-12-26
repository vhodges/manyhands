---
id: 01MARBTZ3BM65AJ164F03S9FQT
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-26T05:06:00.585428276Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read AGENTS.md, the ticket and complete comment history, the full main...HEAD source/test diff, shared storage and runner, and the latest implementer evidence. The new invalid-live-configuration regression passes, and the already-integrated invalid-configuration behavior is preserved. No implementation files changed.

Important — the claimed fail-closed behavior when recorded authority cannot be read is undone by run_observed (src/repository/promotion/run.rs:535-588, especially 582). The new early guard at 738-744 correctly returns Err when recorded_primary fails, but the outer handler then reads the same authority: reconciliation defaults to RecoveryRequired, the reset guard's is_ok_and is false, and the final unapplied-candidate guard's is_ok_and is also false. It falls through to Ok(recovery(...)); make_outcome again labels the unverified integration_oid Merged. Concrete recovery condition: stop before the candidate's ref move, then make the base tree's .manyhands/config.toml blob unavailable/unreadable while leaving the base commit and durable record readable; retry with invalid live configuration. recorded_config cannot read that blob, but canonical_repository_root and load still succeed, so the new fail-closed Err becomes the same false post-integration result. This is a code-inspection finding, not an added corruption reproduction. Preserve the pre-integration error when recorded primary authority is unavailable for an Integrating/Merged candidate (without changing verified post-integration behavior), and add a focused unavailable-recorded-authority regression. This completes the fail-closed requirement from the previous review; fixing only promote_inner cannot enforce it because run_observed reinterprets its error.

Reviewer checks: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, each exact library test passed (1 passed, 0 failed, 0 ignored): repository::promotion::run_tests::integrating_retry_with_invalid_configuration_and_an_unapplied_candidate_reports_no_integration; repository::promotion::run_tests::integrated_configuration_failure_is_ok_pending_even_when_configuration_is_invalid. No sandbox tests were selected or skipped in these reviewer runs. The latest implementer evidence records the local CI tier, required area targets including mutation_confirmation, and SSH filters as passed; it still does not name any skipped sandbox tests. CI remains for the person setting merge_approved.

Next: close the outer error-handler authority-read bypass, add its focused regression, update affected verification evidence, and return to review_ready.

— reviewer, Dijkstra