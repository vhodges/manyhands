---
id: 01M91RN52RPDT4CFHTH3QKMBQT
item_id: 01M90DJNSAKDKAE9PQZT1Q04NX
created_at: 2026-12-05T00:11:59.673910149Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 01, vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`), whose Cycle document, design and plan the owner approved on 2026-12-04. Implementation has started and nothing has landed yet; the names below are as planned, and the execution ledger on that branch (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`) records any change.

Cycle 01 makes `queue`, `priority`, `assignee`, `worker` and `worker_since` keys Manyhands owns on a ticket: they join the ticket's owned keys (`TICKET_KEYS`, `src/canonical/metadata.rs`), so a ticket's `metadata` patch (`invalid_input`) and the `--metadata` filter (`usage_error`) refuse them, and reads no longer list them in `unknown_metadata`.

Whichever of this ticket and Cycle 01 lands second makes sure a declared field cannot redeclare one of those five keys (Cycle 01 document, Explicit Exclusions). Cycle 01 is expected to land first, which leaves that check to this ticket.