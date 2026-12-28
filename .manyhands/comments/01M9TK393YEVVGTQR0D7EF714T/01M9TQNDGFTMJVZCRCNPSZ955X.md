---
id: 01M9TQNDGFTMJVZCRCNPSZ955X
item_id: 01M9TK393YEVVGTQR0D7EF714T
created_at: 2026-12-14T16:55:24.061780984Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read the complete main...HEAD diff, ticket, prior review and implementer's follow-up evidence. Rechecked the atomic status/worker write, replay arguments, reserved/approval status preservation, agent validation and save preservation, guard baseline and desktop worker row/details wiring. The prior failure to resume across the take-status transition is addressed, but its fix introduces the eligibility regression below. No implementation files changed.

Important (P1): src/factory/run.rs:533–541 returns Yes solely because the ticket names the holding worker and is at take_status, bypassing all remaining take predicates (lines 543–555), including readiness computed immediately above. After publication and before a resumed Holding attempt, a person can move queue build to another nonempty queue, assign the ticket elsewhere, or add an open dependency while leaving status and worker unchanged. Those are genuine eligibility changes, not the dispatcher's own status transition, but this shortcut still starts the worker. This contradicts the claim in comment 01M9TQH63R3SWEEMEN97TZATSC that a person's change necessarily changes status or clears the record. Narrow the exception to the dispatcher's status transition; preserve readiness and other applicable field/condition checks. Add recovery regressions alongside the positive published-take case: keep the worker and take_status, change the queue/assignee or readiness so the original agent must not start, and assert no host starts. Preserve the existing successful resume regression.

Checks: git diff --check main...HEAD passed. No Cargo tests rerun: the implementer's reported whole-tree fmt/check/clippy and targeted tests were read; unchanged green tests are not rerun merely for assurance (AGENTS.md). This finding is established by the unconditional return before matches_take, and the positive-only new regression does not cover invalidation. Next: implementer narrows candidacy and adds the negative recovery cases, then reruns the affected tests/checks. Factory sandbox-dependent tests still need an outside-factory run before owner approval; the owner adds the project take_status definition only after the pinned build supports it.

— reviewer, reviewer, Dijkstra