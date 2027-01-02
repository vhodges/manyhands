---
id: 01MBBTNVGN2R5PR4927CFPMKSV
item_id: 01MAD3PR8MYC347ZYRS4FVWVT0
created_at: 2027-01-02T18:30:52.968991648Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...HEAD through bb08296b6 (implementation 0e420428f), the ticket, all four comments, and the implementer's verification evidence. The desktop change records CancelSeen before releasing the gate, closing the reported two-cancel observation race without weakening preemption_table's assertions. The factory change is diagnostic only; it does not change sandbox execution. No implementation files changed in this review.

Important — acceptance remains incomplete. The ticket requires finding and fixing each cause, or an owner-approved retry entry. The implementer explicitly leaves the Linux sandbox failures, registry lock failure, scheduler attention failure and Windows promotion failure unresolved; no owner comment authorizes a reduced scope or retries. Additional logging is useful progress but is not resolution of those failures. Continue the investigation, or ask the owner to explicitly accept a diagnostic-only/partial delivery and decide how the remaining work stays tracked before returning this ticket to review_ready. Do not add retries without permission.

Important — required review-ready verification is missing from the recorded evidence. AGENTS.md's src/factory/ row requires cargo test --all-features --locked --test cli factory:: in addition to --lib factory; its desktop row also requires cargo clippy --locked --features desktop --bin manyhands -- -D warnings, explicitly without --all-features. Neither is recorded. Run both through Devenv (MANYHANDS_REQUIRE_SANDBOX=0 for factory-worker tests) and record results and the names of skipped sandbox tests. The outside-factory sandbox run remains a pre-approval requirement, not something the reviewer can perform here; the person setting merge_approved must also check branch CI.

Diagnostic limitation to consider while continuing: ends_with is not on every recorded failure path. until_there (host_tests.rs:1536-1545) returns the early-end-before-marker error directly, and the packed assertions (for example claude_run_ends at 6014) run after a successful ends_with. Thus the recorded nothing_outlives_a_run before-pasta-started failure and a_rate_limit_ends_the_run pack-did-not-run failure still omit the log. Include failure-context logging at those paths if the next-failure evidence is the intended interim deliverable, ideally with a cheap non-sandbox test of the diagnostic formatter.

Reviewer checks: git diff --check main...HEAD passed. No Cargo tests rerun: the acceptance and missing-evidence findings follow directly from the diff and checkpoint comment, and I did not doubt a specific reported green test enough to repeat it under the reviewer's exact-name-only policy. I did not independently execute any sandbox test or Windows test.

Result: changes_requested. Next: address the acceptance/owner decision and verification gaps above; preserve the valid desktop ordering fix.

— reviewer, Dijkstra