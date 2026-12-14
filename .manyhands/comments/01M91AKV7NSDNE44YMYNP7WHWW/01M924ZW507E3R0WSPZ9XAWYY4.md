---
id: 01M924ZW507E3R0WSPZ9XAWYY4
item_id: 01M91AKV7NSDNE44YMYNP7WHWW
created_at: 2026-12-05T03:47:02.561015868Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Tasks 3, 4 and 5, 2026-12-05.

Task 3 (`e0825822`): human `ticket show` prints `Queue:`, `Priority:` and `Assignee:` after `Team:` (`-` when absent), then `Worker:` and `Worker since:` only when a worker is set; a document prints none (decision 9). Red then green: `human::tests::ticket_show_prints_the_fields_after_team` and the named edit E-4 (`content_show_escapes_metadata_but_preserves_requested_body_bytes`, its anchor moved to `Assignee:`).

Task 4 (`1244f0b9`): the library writes. `TicketFieldsWrite` on the ticket inputs and options; set keeps a key's place and appends a new one, clear removes it, and an untouched invalid value stays as written; the binding keeps the fields beside the metadata patch, so re-entry and replay keep them; a bad value, or a clear on create, is `invalid_input` before anything is read; the digest gains each field only when present, after `metadata`. Red against stubs, then green: the digest test, `ticket_fields_keep_their_place_and_new_ones_follow`, the replay-and-mismatch and refusal tests in `mutation_replay::bindings`, and `cache_loss::a_ticket_create_with_fields_retried_after_the_cache_is_lost`. E-10 green with both pinned digests unchanged, so requests recorded before this Cycle still replay (A5). E-9: default fields at the input literals in 22 files. Reviewed on Opus, with re-entry and digest compatibility as named risks.

Task 5 (`fe23147c`): `ticket create` and `ticket save` take `queue`, `priority` and `assignee` in their JSON input (save takes `null` to clear), checked against their forms with the field named on human stderr; `worker` and `worker_since` are unknown fields. Both input schemas gain the three keys. Red then green: `ticket_authoring::ticket_fields_are_set_cleared_and_kept` and `ticket_authoring::ticket_field_inputs_are_refused`; the input schema tests are green unchanged.

Each task had an independent review: spec compliant and approved, with no Critical or Important finding. The Minor findings are deferred to the final review and listed in the execution ledger (`0ef3a9ce`). The static gates are clean at each commit. Only the named tests have run; the fast tier and the SSH targets run once at review-ready, after the Cycle 03 session's long cargo run ends. `origin/main` has not moved (`cb3721d7`). Next: Task 6, filters.