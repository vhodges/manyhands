---
id: 01MAW7ZJAVMFAHBRZBY4VN6120
item_id: 01M6K06B7H8V7347SRM3XGV7CB
created_at: 2026-12-27T17:15:39.273432808Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...HEAD and the implementation evidence against the ticket acceptance, tracing both previews, the push-evidence lookup, context-step persistence and guarded cleanup. No implementation files changed.

Blocking (P1): the proven push tip is used as deletion authority without proving its work is held by the context being integrated. In src/repository/closure/observe.rs:1414-1420 and src/repository/promotion/observe.rs:1185-1195, any pushed_tip enables deletion; src/repository/promotion/run.rs:1723-1742 then records that OID as the guard. The existing ContextBehindRemote check in promotion/observe.rs:914-916 compares only a tracking ref, which is absent in this case. Concrete sequence: primary contains A; the item branch advances to B and item sync proves a first push of B (no tracking ref); the local context is reset to A while the remote remains at B. Close/promote now sees the local context as contained, skips the child and deletes remote B at its matching guard, although B was never integrated into primary. The guard protects against movement after B, not loss of the already-pushed work in B. Treat the fallback tip as remote context evidence for the ancestry/safety check before planning and executing deletion (or otherwise prove that tip is held by the integrated result). Add regression coverage for a proven tip ahead of/divergent from the contained local context, for close and promotion; keep the remote branch and local context rather than silently deleting. The added tests currently use pushed == local context and do not cover this.

Important verification gap: the review-ready evidence does not account for all of AGENTS.md’s remote-area checks for the sync.rs change: remote_observation, remote_polling, remote_merge_recovery, mutation_remote filters c5_poll_, c4_merging_, c4_republish_, c4_resume_, c5_lifecycle_tracking_, and cli_remote c5_polling_. Run the missing prescribed selections at the next review-ready checkpoint, or identify existing evidence for them; do not rerun unchanged green selections unnecessarily.

Reviewer checks: through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, cargo test --all-features --locked --lib repository::closure::observe::tests::context_behind_remote -- --exact and the corresponding repository::promotion::observe::tests::context_behind_remote both passed (one test each, no skips). These corroborate the existing tracking-backed safety rule, not a reproduction of the new fallback case. An initial command used observe_tests instead of observe::tests and selected zero tests; corrected after listing names. Broad green suites were not repeated.

Next: implementer addresses the unsafe fallback and verification gap, then requests re-review. Status: changes_requested.

— reviewer, Dijkstra