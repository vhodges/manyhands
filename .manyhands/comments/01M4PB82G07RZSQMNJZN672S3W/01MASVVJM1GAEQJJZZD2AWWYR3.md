---
id: 01MASVVJM1GAEQJJZZD2AWWYR3
item_id: 01M4PB82G07RZSQMNJZN672S3W
created_at: 2026-12-26T19:05:05.046808929Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...HEAD at e1075806c4b9e989f576f3735436de16c7b49e62, the ticket and previous review, and the implementer's latest evidence. Checked the pre-insert rebuild integrity check, corruption classification, exclusive cache guard and rename-aside, and cancellation/confirmation/root refusal guards. The previous Important finding about request_records table-root damage is addressed: the expanded regression now exercises both that table and its primary-key index, and both pass. No additional blocking product-code defect found.

Important — required verification is incomplete. The latest implementation comment explicitly says mutation_remote/cli_remote were not run because no files there changed. AGENTS.md's area's-own-tests table instead selects these by the changed product area: src/repository/mutation/execute.rs requires mutation_remote filters a_resume_ and c5_cancel_, and cli_remote filter interruption. Run each required filter through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, record its result (including any skips), and return to review_ready. No rerun of the already-green unchanged local CI tier or other area targets is requested.

Reviewer verification: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test mutation_replay index::a_rebuild_of_a_database_whose_corruption_opening_it_does_not_meet_replaces_it -- --exact` passed: 1 passed, 432 filtered out, 0 ignored, no sandbox tests selected or skipped. Read the existing refusal tests and implementer's broader green evidence rather than rerunning them. Worktree was clean; no implementation files changed.

Next: supply the missing area-filter evidence, then review again. The unchanged direct-domain rebuild limitation and proposed recovery-action wording follow-up are noted, not additional blockers for this supported mutation-boundary fix. Branch CI remains for the person setting merge_approved to check after dispatcher publication.

— reviewer, Dijkstra