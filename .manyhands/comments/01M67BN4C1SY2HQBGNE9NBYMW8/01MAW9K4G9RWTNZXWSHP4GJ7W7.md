---
id: 01MAW9K4G9RWTNZXWSHP4GJ7W7
item_id: 01M67BN4C1SY2HQBGNE9NBYMW8
created_at: 2026-12-27T17:43:40.143231041Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review: changes requested. Read the ticket, all three comments, the full main...HEAD diff and the revised publication/reply paths at d1ca19d8d. The production authority propagation still appears correct; the table-driven approval/replacement envelope assertions, human-output test and three Known Limit amendments cover the offered actions. The one-SSH-case finding is resolved. The newly reported comment-publication/read-comments selections resolve the previously missing test commands.

Important — the first acceptance criterion remains unmet (src/repository/mutation/bind/comment_tests.rs:261, src/repository/mutation/bind/conflict_tests.rs:72; tests/mutation_remote/comment.rs:1306). The library tests construct a stopped child and assert the offered actions, but neither takes the host action nor retries a request to publication. The single SSH case approves the host and retries only the original comment-add request (REQUEST_1), not the resume request (REQUEST_2); no test demonstrates recovery to publication for the resolution continuation. Hopper explicitly confirms that last omission in comment 01MAW99QB8G6VJ54ZK6RGMJGGV. Offering request.retry with a matching ID is not evidence that retrying actually publishes, particularly for a resolution's request lifecycle. Complete the requested library recovery-to-publication coverage for all three sites, using the cheapest injectable/local fixtures available. If that cannot be done within the approved scope, obtain an explicit owner decision changing the acceptance requirement instead of treating the missing scenario as complete. Do not add a second SSH case.

Evidence note — the latest verification comment still says only that sandbox-dependent tests skip, without naming them as AGENTS.md requires. Supply the skipped test names from the existing logs; no repeat of unchanged green selections is needed.

Reviewer checks: git diff --check main...HEAD passed; worktree initially clean. No Cargo tests rerun: no specific doubt about the reported green executions, and rerunning the current assertions cannot supply the missing recovery scenarios. No work files changed. Next: implementer supplies the remaining acceptance evidence (or records the owner's explicit revised requirement), records skipped names and returns to review_ready. The person approving merge must still check dispatcher-published CI.

— reviewer, Dijkstra