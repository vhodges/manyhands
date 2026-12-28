---
id: 01MAW76PP62DQ6HGCD8Y3M6TEY
item_id: 01M8KFT1KMYNP29PMA1PTAV81X
created_at: 2026-12-27T17:01:57.574606059Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...HEAD at 48bb33b702b44efcc6bebe77ab91e8004dd6b2cf against the ticket and AGENTS.md, including the shared retirement helper, its close/promote callers and the poll's retained-intent restart. The repository/kind/item-scoped DELETE is in the retirement transaction and appears appropriately scoped. No implementation files changed by this review.

Important — the ticket's requested reproduction is absent. src/repository/cleanup_tests.rs:1555 seeds SQL rows and calls retire_context directly; it never materializes through the poll, completes a close/promote/context cleanup, or polls a reappearing branch at a new tip. The implementer's comment explicitly confirms that omission. Add a local library regression covering the requested lifecycle-to-repoll sequence (table-driven across the relevant lifecycle paths where practical), demonstrate failure without the fix, and assert that the second materialization uses the new tip and a new intent rather than the previous owner/target. No new SSH case is needed. The helper-level test can remain for isolation and transaction coverage.

Important — review-ready verification is incomplete. The evidence reports static gates, e2e and unit filters, but not ticket_closure, document_promotion or CLI lifecycle integration coverage, and explicitly omits the required existing mutation_remote/cli_remote lifecycle filters because this is SQL-only. AGENTS.md requires the area's own integration tests and case filters for behavior reached by the change; SQL-only is not an exemption. Run and record the closure/promotion integration targets and their prescribed existing SSH case filters, using MANYHANDS_REQUIRE_SANDBOX=0 in this worker and naming any skipped tests. Do not rerun already-green unchanged checks unnecessarily.

Reviewer check: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::cleanup::tests::retire_context_settles_the_poll_materialization -- --exact — passed, 1 test, no ignored/skipped tests. This confirms the supplied helper-level assertion but does not fill the missing lifecycle/poll regression. No broad suites rerun.

Next: implementer addresses the missing regression and verification evidence, then returns for review. Setting changes_requested.

— reviewer, Dijkstra