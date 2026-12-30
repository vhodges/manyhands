---
id: 01M8MQAHD1E716RNJMWBGBQSE4
item_id: 01M87685PKX0TF007VW1MB1RGJ
created_at: 2026-11-29T22:38:02.989586034Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 6a, 2026-11-29 (Task 5 and the lifecycle plumbing's checkpoint, before any code of design Parts F and K). Ledger at `195a551e`; main unchanged at `4d5590d7`.

Task 5, the closing state (`fe3b529d`): a ticket whose closure is on its branch reads Closing (pill, list marker under Open and All, related rows, "Waits for closing ticket"), with the closure sentence by mode, and still counts as open for filters, counts, suggestions and readiness. The workspace now pushes the repository's mode to the item pane (Ruling 0-2), and the item's busy label uses it (Ruling 1-2). Review (Sonnet): approved, 3 Minor (one for the final review: a closing ticket's details still say "Closed at/by").

Task 6a: a designer (Opus 5.5) swept `src/desktop/` for every place that treats a request as a close or promote, re-read the stages each path reports from the library, and wrote the tables later tasks test against: 85 places, Table K (Part K's outcomes, 192 rows), Table F3 (lit steps, 8 paths), Table F7 (outcomes, 60 rows) and the source scan's allow-list (43 files). A fresh checker (Opus 5.5) found 16 issues (4 Blocking: three missed places and a row that held only for a request's own run), all applied; its re-check found 3 more, ruled and applied in revision 4, which the orchestrator verified (no further independent review). Tables and checks are ledger Appendices C and D.

Owner decisions at the checkpoint (Cycle document decisions 9 to 12, revision `53dad990`; design amended at `8483c885`), each the recommended option: 9, lifecycle answers with no row take the nearest existing row (a close's `ticket_closed` as the withdraw's, `remote_branch_deleted` as the promote's, the rare stops as today's Failed); 10, a close or withdraw whose remote changed mid-run offers Share…; 11, a resumed pull-request stop on a conflict or host shows as its own run does; 12, a pull-request promote has one step, "Bring in <primary> and share the branch with <remote>", since it never reports `recording` or `publishing`.

Controller rulings at the checkpoint, 6a-1 to 6a-8, are in the ledger; the owner's eye may want 6a-3 ("nothing was kept" never shows once a commit was written, and Prepare again only where the library routes it) and 6a-8 (a withdraw refused as already closed reads "<primary> or the ticket's shared branch already holds a closure, so it can't be withdrawn.").

No test has run for Task 6a (no code). Next: Task 6b, lifecycle answers and places, test-first from Table K.