---
id: 01M91RN82MP2WD4H24RBQ8ACPZ
item_id: 01M91AM397WJBTKNPQ4TMS3ZZ5
created_at: 2026-12-05T00:12:38.044606033Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 01, vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`), whose Cycle document, design and plan the owner approved on 2026-12-04. Implementation has started and nothing has landed yet; the names below are as planned, and the execution ledger on that branch (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`) records any change.

Agents' conditions reuse Cycle 01's library filter type, `TicketFilter` in `src/repository/read/items.rs`: "any of" lists (`Vec`) for `status`, `ticket_type`, `project`, `team` and `priority` (`Vec<u32>`), and `PresenceFilter { Any, AnyOf(Vec<String>), Absent }` for `queue` and `assignee`. Values compare exactly and case-sensitively, and a field with a problem reads as absent.

In that type an empty list is no condition, for every field, and `PresenceFilter::AnyOf(vec![])` is the same as `Any` (Cycle 01 decision 8). So this Cycle must refuse a definition's empty list rather than read it as "any". On the command line `--queue` with `--no-queue`, and `--assignee` with `--no-assignee`, are a `usage_error` (decision 4).