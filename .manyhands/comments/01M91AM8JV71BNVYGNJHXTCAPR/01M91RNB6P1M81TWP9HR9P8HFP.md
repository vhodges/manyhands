---
id: 01M91RNB6P1M81TWP9HR9P8HFP
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-05T02:46:05.864662616Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 01, vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`), whose Cycle document, design and plan the owner approved on 2026-12-04. Implementation has started and nothing has landed yet; the names below are as planned, and the execution ledger on that branch (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`) records any change.

Cycle 01 orders tickets within one repository: ready and blocked work and each batch of the plan by priority (a ticket with none comes last, smaller first), then ID. Choosing work across the repositories an agent serves applies the same rule to the items' `priority` and `id` (Cycle 01 document, Explicit Exclusions).

Cycle 01 reads `worker` and `worker_since` but writes neither: no input takes them, the `metadata` patch refuses them, and `ticket create` and `ticket save` keep them as the file has them. The dispatcher's writer of the record is this Cycle's. `invalid_worker` reports a bad `worker`, a bad `worker_since` (an RFC 3339 time in UTC), or one without the other, and both then read as absent (decision 2). "Not taken by any agent until it is fixed" (`MH-FIELD-005`) is this Cycle's rule; Cycle 01 reports the problem it reads.