---
id: 01MAX5WKCJEDZQQCQDD3AE7TNX
item_id: 01MAVWND0EVXTEX4G6GKD7FB3Z
created_at: 2026-12-28T01:58:11.932032626Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed the full main...HEAD diff, the ticket's acceptance, the primary publication-evidence helper and its poll call site, CLI guidance, published/installed skill changes, and Hopper's verification evidence. No work files changed.

Important — preserve the published-then-deleted primary's existing answer (src/repository/remote/poll.rs:285-292; src/repository/remote/poll_tests.rs:6993-7016). The ticket explicitly says "A main that was published and is now absent keeps today's answer: only the never-published case changes." On main, the primary supplies None to absent_tracking_state and therefore reads HistoryUnknown even when a tracking ref or publication marker exists. The new absent_target_state passes ObservedPublished through the context classifier, changing that primary to RemotelyDeleted. The new regression test explicitly expects this additional behavior change, and poll-results.md documents it. For the primary, change only NeverPublished to Unpublished and retain HistoryUnknown for the other evidence cases; preserve the context classifier. Adjust the published-then-deleted assertions and skill wording accordingly. Alternatively, obtain an explicit owner decision approving the broader contract change before implementation/review proceeds.

Verification: ran `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::poll::tests::absent_primary_is_unpublished_only_when_never_published -- --exact`: 1 passed, 0 failed, no sandbox skips. That pass confirms the test currently pins the extra behavior change rather than the requested preservation. An initial command used the file name poll_tests as the module path and selected zero tests; the corrected command above selected the test. Other green tests were not rerun, per the reviewer policy.

Evidence follow-up: Hopper's comment lists only c5_poll_ and c4_merging_ of the remote area's five required mutation_remote filters; c4_republish_, c4_resume_, and c5_lifecycle_tracking_ are not recorded. Complete or account for these checks when returning to review_ready, and name the sandbox_or_skip tests skipped rather than describing them collectively, as AGENTS.md requires.

Result: changes_requested. Next: implementer addresses the acceptance mismatch and completes the verification record; no push, workflow dispatch or closure performed.

— reviewer, Dijkstra