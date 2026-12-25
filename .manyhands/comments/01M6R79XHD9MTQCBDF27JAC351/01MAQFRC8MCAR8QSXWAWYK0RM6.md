---
id: 01MAQFRC8MCAR8QSXWAWYK0RM6
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-25T20:55:13.001664809Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read AGENTS.md, the ticket and both implementer comments, the complete main...HEAD source diff, shared lifecycle storage and reconciliation, and the mutation binding's effect reporting. The ordinary descendant-main reset preserves the closure checkpoint and can finish with one merge. No implementation files changed.

Important — unapplied candidates still become post-integration outcomes on recovery paths (src/repository/promotion/run.rs:910-924, 570-583, 2980-2983, 3072 onward). When main diverges from the recorded base rather than strictly descending from it, reset_stale_integration correctly refuses the reset, but the caller still returns Ok(recovery(...)). recovery -> make_outcome constructs PromotionIntegration::Merged using the unapplied integration_oid; reached_effects then reports integration Complete and that candidate as commit_oid. This violates the ticket's explicit requirement that an Integrating record never return a post-integration outcome unless main contains the candidate. The partial-checkout case has the same reporting hole: its unchanged test checks cleanup and checkout preservation, not integration truth. Return a pre-integration recovery_required stop for unverified candidates while retaining the durable row, and reserve a post-integration outcome for verified reachability. Add coverage for non-descendant main and for the partial checkout's integration reporting.

Important — the requested public mutation-result regression is missing. The new tests call the lifecycle library and do not assert effects.integration NotRequested / no unapplied commit_oid through ticket close, document promote or lifecycle operation resume. A local-only public-boundary test (in an appropriate existing non-SSH target if preferred) is not a transport test and does not conflict with the SSH-by-exception policy. Add it so the user-visible false-success defect, including recovery paths, is pinned rather than just the storage reset.

Reviewer checks: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, the following exact library tests each passed (1 passed, 0 failed, 0 ignored): repository::closure::run_tests::integrating_retry_after_main_moved_resets_the_unapplied_candidate_and_merges_once (checked the Closing/base/checkpoint back-transition and subsequent merge); repository::promotion::run_tests::integrating_retry_with_partial_checkout_is_pending_until_verified_baseline_repair (checked the acceptance-highlighted recovery path, whose assertions currently omit integration truth). No sandbox tests were selected or skipped by these reviewer runs.

Verification gap in implementer evidence: the required closure/promotion mutation_remote and cli_remote filters were not run, and skipped sandbox test names are not recorded. AGENTS.md requires the area filters at review-ready; run them with the factory sandbox override and record actual results/skips, or leave an explicit unresolved verification blocker. CI remains for the person setting merge_approved. Next: fix the recovery outcome, add the public-effect assertions, complete the required evidence, and return to review_ready.

— reviewer, Dijkstra