---
id: 01MARP0NBG3K5EKYG6YZEYYZJD
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-26T08:03:50.08318295Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read AGENTS.md, the ticket and complete comment history, the full main...HEAD source/test diff, the shared runner and outcome construction, and the latest implementer evidence. The outer-handler fail-closed change addresses the previous finding for invalid live configuration; its new regression passes. No implementation files changed.

Important — valid live configuration still bypasses the unavailable-recorded-authority guard (src/repository/promotion/run.rs:887-892). Stop before applying a candidate so the row is Integrating/Merged, then make the base configuration blob unreadable as the new test does, but leave the live .manyhands/config.toml valid. The early invalid-live-configuration branch is skipped, continue_cancellation succeeds, and recorded_primary fails at the bound_primary match. The integration_oid-present arm returns Ok(recovery(...)) directly. run_observed returns Ok results unchanged at lines 496-499, so its newly fixed map_or(true, ...) guard never runs. recovery -> make_outcome still constructs a post-integration outcome from the unapplied candidate and the public binding reports integration Complete with that OID. The new regression always invalidates live configuration, so it does not cover this adjacent route. This is established by code inspection, not a new corruption reproduction. Fail closed for an unverified Integrating/Merged record at this recorded-primary failure exit as well (or enforce the invariant at a common outcome boundary), retain the row, and extend the unreadable-recorded-configuration regression to both valid and invalid live configuration. Preserve recovery outcomes for already-integrated records. This is the same existing acceptance invariant, not a new scope request.

Reviewer checks: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, each exact library test passed (1 passed, 0 failed, 0 ignored): repository::promotion::run_tests::integrating_retry_with_unreadable_recorded_configuration_reports_no_integration; repository::promotion::run_tests::integrated_configuration_failure_is_ok_pending_even_when_configuration_is_invalid. The first command initially timed out during compilation at 120 seconds; rerunning with a longer timeout completed successfully. No sandbox tests were selected or skipped in these reviewer runs. The implementer reports the local CI tier, area targets and required SSH filters as passed; its generic sandbox-skip statement still supplies no actual skipped test names. CI remains for the person setting merge_approved.

Next: close the valid-live-configuration recovery exit, extend the focused regression, update affected verification evidence, and return to review_ready.

— reviewer, Dijkstra