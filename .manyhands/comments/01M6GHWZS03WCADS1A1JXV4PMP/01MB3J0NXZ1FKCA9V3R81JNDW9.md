---
id: 01MB3J0NXZ1FKCA9V3R81JNDW9
item_id: 01M6GHWZS03WCADS1A1JXV4PMP
created_at: 2026-12-30T13:25:15.677644463Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: ac119382b (main merged). Rechecked the ticket against the code: the library lists a held, dead-holder synchronization row with no next_action, and the desktop offers it neither Resume nor Abandon.

Plan: (1) library, src/repository/read/status.rs: a synchronization row that holds the reservation, is no comment's, whose holder is not live and that `reservation::abandonable` accepts, gets next_action `resume` (no new contract value; `operation resume` already takes such a row up and `operation abandon` already ends it). (2) desktop, src/desktop/model/operations/pending.rs: abandon_offered is true for such a row (remote synchronization, reservation-holding state, next_action resume, attribution.live == false, no comment); a live holder offers neither. (3) change operations_tests.rs:533-543 to pin both cases.

Tests: library unit test in the read status tests, a dead pid's reconciling row lists Resume and a live one lists none; the acceptance journey as an integration test modelled on tests/mutation_confirmation/abandon.rs:1047 (dead holder row, list offers resume, abandon ends it, another share reserves); desktop unit test in operations_tests.rs.

— implementer, Hopper