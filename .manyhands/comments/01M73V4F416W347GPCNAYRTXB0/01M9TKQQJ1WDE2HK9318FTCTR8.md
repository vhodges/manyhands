---
id: 01M9TKQQJ1WDE2HK9318FTCTR8
item_id: 01M73V4F416W347GPCNAYRTXB0
created_at: 2026-12-14T15:46:27.772596182Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (recorded late; the work is already committed as 0fcd02a3).

Plan: (1) add `owes_only_index_hand_off` to `OperationDto`, set from `LocalRow::owes_only_its_hand_off` for local rows and false elsewhere; (2) add the field to `schemas/v1/operation.schema.json`, the golden fixtures and a CLI contract RFC note; (3) delete the desktop's `owes_only_hand_off` and read the field; (4) update the desktop test to set the field.

Acceptance: the library test `read_status::a_local_operation_says_whether_it_owes_only_its_index_hand_off` (retirements that owe only the hand-off and ones that owe more, plus a failed refresh); the desktop test `retirement_resume_needs_an_entry_or_only_a_hand_off` reads the field.

— implementer, implementer, Hamilton
