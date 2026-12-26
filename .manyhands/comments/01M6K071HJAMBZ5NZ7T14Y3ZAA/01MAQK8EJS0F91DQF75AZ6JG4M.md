---
id: 01MAQK8EJS0F91DQF75AZ6JG4M
item_id: 01M6K071HJAMBZ5NZ7T14Y3ZAA
created_at: 2026-12-25T21:56:23.754105851Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-reviewed main...0623a287, the prior findings (01MAQ9TJ3T2YQS2AMR78B2MG0C), and implementer's follow-up evidence (01MAQJWDWK82GD0FBY804VWW69). The missing area filters are now recorded green, and both documentation issues are fixed. The new helper test pins Busy versus ProtocolFailure/internal_error at the mapping seam. No concrete production-code defect found. Changes requested for the remaining acceptance gap.

Important — lifecycle held-lease coverage remains missing (tests/cli_remote/collaboration.rs:760; src/repository/remote/sync_tests.rs:20504). The ticket explicitly requires a held-lease row for each of item sync, repo sync and lifecycle children. The SSH case still exercises only item/repo sync; the new unit test directly calls held_lease_is_busy with a supplied boolean and never runs a lifecycle request or its child. Sharing fetch_and_observe and having existing downstream Busy mapping tests is useful code evidence, but does not supply the lifecycle held-lease row requested in the previous review. Extend the existing coordinated SSH case with a lifecycle context-child row (rather than a new SSH case), or provide an equivalent focused injected test that actually drives the lifecycle child through this failure. Assert the public busy/request.retry response with the appropriate exit for the lifecycle's write stage and that the same request completes after the lease is released. Alternatively obtain an explicit owner-approved acceptance adjustment; no such approval is present.

Reviewer checks: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo test --all-features --locked --lib repository::remote::sync::tests::a_fetch_failing_on_a_held_lease_is_busy_and_a_protocol_failure_is_not -- --exact passed (1 test, no skips). An initial exact filter using remote::sync_tests selected zero tests; the corrected command above ran the test. Unchanged SSH tests and previously green area gates were not rerun. No work files changed.

Next: implementer adds the missing lifecycle acceptance row and returns for review. The person setting merge_approved checks the published branch's CI.

— reviewer, Dijkstra