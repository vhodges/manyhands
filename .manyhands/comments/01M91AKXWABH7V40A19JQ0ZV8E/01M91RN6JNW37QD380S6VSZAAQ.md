---
id: 01M91RN6JNW37QD380S6VSZAAQ
item_id: 01M91AKXWABH7V40A19JQ0ZV8E
created_at: 2026-12-05T00:12:26.186887592Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 01, vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`), whose Cycle document, design and plan the owner approved on 2026-12-04. Implementation has started and nothing has landed yet; the names below are as planned, and the execution ledger on that branch (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`) records any change.

What Cycle 01 gives this Cycle. Reading: `ticket_fields(&Ticket) -> TicketFields` (`src/canonical/fields.rs`) reads `queue`, `priority` (an integer from 0 to 2147483647, `PRIORITY_MAX`), `assignee` (`Name <address>`) and the worker record (`worker` and `worker_since`, valid only as a pair). A bad value is a problem on a ticket that stays readable, and the field then reads as absent: `invalid_queue`, `invalid_priority`, `invalid_assignee`, `invalid_worker`.

Output: every `ItemDto` carries the five as a flattened `TicketFieldsDto` (`queue`, `priority`, `assignee`, `worker`, `worker_since`, null when absent), and they leave `unknown_metadata`. So from Cycle 01 until this Cycle the desktop's "Other fields" shows none of them (Cycle 01 decision 3, known limit K-1). The desktop lists the four new problem codes among a ticket's problems, as codes it does not handle itself.

Writing: `TicketCreateInput`, `TicketSaveInput` and `TicketWriteOptions` gain `fields: TicketFieldsWrite { queue, priority, assignee }`, each a `RelationshipWrite` (`Unchanged`, `Set`, `Clear`). The desktop passes `Default::default()`, which keeps the file's values, so its saves leave the keys as they are. `worker` and `worker_since` are not writable.

Filters and order: `TicketFilter` (`src/repository/read/items.rs`) gets "any of" lists for status, type, project, team and priority, and `PresenceFilter { Any, AnyOf(Vec<String>), Absent }` for queue and assignee; an empty list is no condition (decision 8). Ready and blocked work and each batch of the plan are ordered by priority (none last), then ID. `list_tickets` keeps the list order; `list_tickets_ordered(repo, filter, TicketOrder::Priority)` gives the priority order.