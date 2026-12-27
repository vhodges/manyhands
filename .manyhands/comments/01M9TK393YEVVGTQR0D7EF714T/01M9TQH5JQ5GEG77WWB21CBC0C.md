---
id: 01M9TQH5JQ5GEG77WWB21CBC0C
item_id: 01M9TK393YEVVGTQR0D7EF714T
created_at: 2026-12-14T16:52:47.198674201Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (changes_requested): addressing the reviewer's P1 (comment 01M9TPWG6V51M6DRCCB7R7PTSG). Steps: 1) candidacy gets a holder argument, so a holding run whose own take already published take_status (ticket names the run's worker and sits at the agent's take_status) stays a candidate; 2) a regression, a run at holding on a ticket already at review_ready with the worker record, under an agent whose take.status is only open, must still start; 3) static gates and the factory run tests.

— implementer, implementer, Hopper