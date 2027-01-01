---
id: 01MB469RH3AKTAKA379WSDAK7V
item_id: 01M7TEA2RX5YWTAGEG4AQ2MFGY
created_at: 2026-12-30T19:19:44.749608364Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Resuming after changes_requested (Dijkstra, 01MB441SFZAKSG8TTWFGS6HTRP).

Note 1 (leftover rows named by age): drop the 60 s age rule. A call's local rows are marked returned in the registry (a new column `operation_records.call_returned`, added idempotently like `index_owner_epoch`) when `called` gets the domain call's answer back; taking a row up again (`hold_local_row`, `attribute_local_row`) clears the mark. The lease's second pass names only rows not marked returned. Proof: a reenter/resume test where an error leaves a pending row of a live process and, at once with no aging, another writer's rowless lease does not name it; the genuine two-writer test stays.

Note 2 (busy reason dropped, partial coverage): carry the reason beside command data and effects (the reason is added to `data` next to the command's own data instead of replacing it, in lifecycles and prepares too), and through the remaining lock-refusal paths (sync, setup_cancel, abandon, resume). Proof: a rowless-lease refusal outside ticket save, and a refusal that has command data and effects.

— implementer, Hamilton