---
id: 01MB4P62GJATWM4JW22CJ7R8GK
item_id: 01M6K0600RYRT2KXG632QY1P39
created_at: 2026-12-30T23:57:45.939536883Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
## Re-review: changes requested

Reviewed main...HEAD at 47d020cf2, including corrective commit 76e2082d6, the earlier review, owner option-A approval, and both review-ready evidence comments. The earlier advertisement-before-capture window is addressed by the pre-connection baseline, and the publication-specific floor now rejects fetched tips that do not contain the verified push. No implementation files changed.

Important — src/repository/transport/remote.rs:1076-1083, 1091-1097 and advanced_past: a verified-push advance still fails a concurrent fetch when that fetch advertises a descendant beyond the advance. Concrete valid ordering, with A -> B -> C: tracking is A; a publication pushes and verifies B, but has not yet run its local tracking move; a peer publishes C on top of B; a concurrent fetch captures A and downloads advertised C; the publication advances tracking A -> B before the fetch validates/writes. Now old=A, current=B, oid=C. current != old and advanced_past returns false because B is not C or a descendant of C, so the fetch returns ProtocolFailure solely because of the publication advance. The CAS-failure recovery at 1094 has the same gap if the advance falls after validation. This contradicts the ticket's explicit requirement that the advance never makes a concurrent poll or synchronization fail. It also affects publication refreshes: the floor permits C but the following old-tip check still rejects B. Please handle a compatible intervening advance that remains an ancestor of the advertised tip without failing or moving tracking backwards/beside, while retaining normal remote-rewrite policy. Extend the checkpoint regression to the intermediate-tip case (advance to B while fetching C), at TrackingDownloaded and BeforeTrackingWrite, and assert fetch success with safe tracking. The existing test varies current equal to or beyond the advertised tip only, so it misses this ordering. This finding is confirmed by the code path, not by adding or changing a test in the reviewer worktree.

Verification: through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, reran exactly repository::remote::sync::tests::tracking_cases::a_local_advance_after_a_fetchs_advertisement_is_not_written_back and repository::remote::sync::tests::tracking_cases::a_publication_refresh_writes_only_a_tip_that_holds_the_push, each with cargo test --all-features --locked --lib <name> -- --exact. Both passed: 1 test each, 0 failures, 0 skipped. Reviewed the implementer's recorded local-CI and area results; did not repeat green suites, run the regression suite, dispatch CI, fetch or push.

Next: implementer addresses this remaining concurrency case and its regression coverage, then re-review.

— reviewer, Dijkstra