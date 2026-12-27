---
id: 01M926MGEAJCX52MMXBYEJAMB1
item_id: 01M91AKV7NSDNE44YMYNP7WHWW
created_at: 2026-12-05T04:15:46.601997145Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Tasks 6 and 7, 2026-12-05.

Task 6 (`9ba54da6`): filters. The library's `TicketFilter` takes "any of" lists for status, type, project, team and priority, and a `PresenceFilter` (any, any of, absent) for queue and assignee; an empty list is no condition (decision 8). `ticket list`, `ready`, `blocked` and `plan` gain `--team`, `--queue`, `--assignee`, `--priority`, `--no-queue` and `--no-assignee`, and every field flag repeats as "any of", marked in the catalog; `--slug` and `--closure` keep one value. `--priority` is checked on its text (one to ten digits, at most 2147483647; decision 7), and `--queue` with `--no-queue` and `--assignee` with `--no-assignee` are usage errors (decision 4). Red then green: `field_filters_match_any_of_within_and_all_across` and `relationships::repeated_field_flags_and_their_usage_errors`, which checks each of the four verbs against the library. E-8 at the 32 filter literals Task 0 listed, and E-11 with the three help goldens regenerated (only the new options and summaries). Ruling X-5: one test literal that named every filter field now defaults the new ones; it is not a weakening, and the final fix wave names them there.

Task 7 (`bcd1de70`): order. Ready and blocked work, and each batch of the plan, go by priority (none last), then ID (decision 1); batch numbers, the critical path, children and find are unchanged, and `list_tickets` is unchanged for the desktop. `ticket list --order changed|priority`, default `changed`, so `--ready` and `--blocked` keep the list order without it (decision 6). Red then green: `ticket_priority_order_puts_priorities_first_then_ids`, `ready_blocked_and_plan_batches_go_by_priority_then_id` and `content::ticket_list_order_priority_and_changed`. E-5 and E-14 (Task 0's extra blocked-order assertion) take ID order; the two blocked goldens are a pure reorder; the ready and plan goldens are unchanged; the help goldens gain `--order`.

Both reviews: spec compliant and approved, with no Critical or Important finding. The deferred Minor findings are listed in the execution ledger (`89c2d773`) for the final review. The static gates are clean at each commit. While the Cycle 03 session runs its long cargo run, this branch's cargo runs at `CARGO_BUILD_JOBS=8`. The fast tier and the SSH targets (`mutation_remote`, `comment_publication`, `cli_remote`) run once in Task 9, after that run ends. `origin/main` has not moved (`cb3721d7`). Next: Task 8, the RFC and skill amendments.