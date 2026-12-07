---
id: 01M91RN9KMS9F1RTFBGKDWD7W7
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-05T00:12:43.576164336Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 01, vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`), whose Cycle document, design and plan the owner approved on 2026-12-04. Implementation has started and nothing has landed yet; the names below are as planned, and the execution ledger on that branch (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`) records any change.

A field with a problem reads as absent, so `ticket_fields` cannot tell `queue: 7` from no queue. The guard's rules on fields ("no `queue`, `assignee`, worker record") must test the raw keys in the front-matter mapping, not the values Cycle 01 reads (Cycle 01 document, Explicit Exclusions).

The problem codes are `invalid_queue`, `invalid_priority`, `invalid_assignee` and `invalid_worker`. `invalid_worker` covers a bad `worker`, a bad `worker_since`, or one without the other, and both then read as absent (decision 2). All five keys are owned: a `metadata` patch refuses them.