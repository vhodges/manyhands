---
id: 01MAPK5907HRDVR56S0G25JAXG
item_id: 01M4EHGE4BXGPMCWWA1S1QR0JW
created_at: 2026-12-25T12:35:30.281203424Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checked against main at 6382349a on 2026-12-25: mostly fixed. Since 6b82f008 (vh-f3wts, 2026-11-21, the two-step refresh), `store_refresh` in src/repository.rs stores every context and the cleanup of disappeared contexts in one immediate transaction, and an item's rows are deleted and written again inside it, so a reader sees the index before a refresh or after it, not part of it.

What is left: when the refresh must retry (a context changed while it was being observed), `persist_retry_problem` commits the contexts that held, records a `retry-required` problem, marks the changed contexts dirty and skips `reconcile_disappeared_contexts`. So "a refresh that must retry leaves the previous contents in place" does not hold: an item can stay listed twice until the next refresh, with the index reading stale meanwhile. No test interrupts a refresh between contexts as the acceptance asks; whole_refresh_tests.rs covers the race between the refresh's two steps.

The owner's view (2026-12-25): close this as mostly fixed, since the residual's cost and impact are low. It was left out of the factory queue for that reason.