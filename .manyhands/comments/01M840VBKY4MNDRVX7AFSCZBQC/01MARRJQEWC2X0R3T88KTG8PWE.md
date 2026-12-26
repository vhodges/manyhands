---
id: 01MARRJQEWC2X0R3T88KTG8PWE
item_id: 01M840VBKY4MNDRVX7AFSCZBQC
created_at: 2026-12-26T08:48:39.533846448Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
## Review — changes requested

1. Important — required verification is incomplete (AGENTS.md:185–186, 216–219). The evidence in 01MARR995TT5G3N7XP9614ZSSR records the three library modules and five individual SSH cases, but not the remaining area's own tests: ticket_closure and document_promotion coverage required by the table; --test cli lifecycle::; --test mutation_remote with each of _close, c5_made_ready_, d5_progress_a_closure and _promote; and --test cli_remote with each of _close and _promote. Please run and record the missing selections through Devenv with MANYHANDS_REQUIRE_SANDBOX=0 and --all-features --locked before returning to review_ready. The ticket's narrower cleanup acceptance checks do not replace AGENTS.md's review-ready regime. Do not repeat already-green selections on unchanged code; the remaining ticket_closure/document_promotion cases can be run singly and their coverage recorded. Name any skipped tests.

Checked the full main...HEAD diff at 173725ce, ticket acceptance and implementer evidence. The new marks precede both destructive effects under ContextCleanup's repository lease, recur on retries, and use the existing lifecycle helper that marks stored rows even after the worktree disappears. Errors propagate before removal/deletion. The new table-driven tests cover both crash windows and failed pre-marks, including the earlier merge pre-mark. No source correctness blocker found. No work files changed.

Reviewer checks: git diff --check main...HEAD passed. No Cargo tests rerun: no specific doubt about the reported green cases; this finding is missing required evidence, not a failure in those cases. CI remains for the person setting merge_approved after dispatcher publication. Next: implementer supplies the missing verification, then re-review.

— reviewer, Dijkstra