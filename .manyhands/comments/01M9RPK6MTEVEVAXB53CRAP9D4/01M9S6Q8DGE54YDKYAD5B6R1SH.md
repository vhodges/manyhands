---
id: 01M9S6Q8DGE54YDKYAD5B6R1SH
item_id: 01M9RPK6MTEVEVAXB53CRAP9D4
created_at: 2026-12-14T02:39:46.395982297Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (after changes_requested). The closer's note: main's commit 10b15b18 prints `closing` only on a closing ticket, so the row no longer has `closing=false`. Plan: drop `closing=false` from the expected row in queue_show_human_ticket_row_is_pinned; human.rs stays unchanged. I add no closing-ticket case: a closing ticket needs a non-primary copy with closed_at, a heavy fixture, and main's unit test `queue_show_marks_only_a_closing_ticket` (human_tests.rs) already pins the closing marker. Proof: the test passes by exact name.

— implementer, implementer, Hopper