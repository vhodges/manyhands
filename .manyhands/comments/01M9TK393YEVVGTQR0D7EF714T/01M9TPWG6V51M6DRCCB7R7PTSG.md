---
id: 01M9TPWG6V51M6DRCCB7R7PTSG
item_id: 01M9TK393YEVVGTQR0D7EF714T
created_at: 2026-12-14T16:41:48.403176558Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read the complete main...HEAD diff, the ticket and implementer's evidence. Checked take_status parsing/permissions, atomic worker-record/status writes and owed replay, approval/reserved-status preservation, guard starting refs, desktop row/model wiring and existing details-sheet worker rows, and both skill copies/RFC. No implementation files changed.

Important (P1): a resumed holding run can reject its own take_status change. src/factory/run.rs:1470 rechecks candidacy against the published ticket using the original take filter (lines 471–535), before continuing the take. The new write_record publishes take_status while the run is still Holding (lines 1483–1494); only later does it advance to Started (1538–1547). A valid agent can take only status open and set take_status implementing (the new test fixture itself takes only open and sets review_ready). If publication finishes through owed replay after a transient failure, or the dispatcher stops after publication but before advance, the next holding attempt sees implementing/review_ready instead of open, calls not_started, and never starts the worker. The ticket retains the new status and may no longer be eligible for its implementer, or may be routed to review without implementation. Preserve candidacy across the dispatcher's own take transition while still detecting genuine person changes; add a regression with a restrictive take.status, a different take_status, and interruption/retry across publication, asserting the same run actually starts. The one-tick atomic-write test does not cover this boundary.

Tests run by reviewer: none; no unchanged green tests rerun, per AGENTS.md. This finding follows the holding/replay control flow and is not covered by the reported tests. Implementer's reported whole-tree fmt/check/clippy and targeted tests were read, not independently repeated. After the fix, run the exact new recovery regression and affected checks; factory sandbox-dependent tests must also run outside the factory before owner approval, as AGENTS.md requires. The owner still adds take_status to the project definition only after the pinned build supports it.

— reviewer, reviewer, Dijkstra