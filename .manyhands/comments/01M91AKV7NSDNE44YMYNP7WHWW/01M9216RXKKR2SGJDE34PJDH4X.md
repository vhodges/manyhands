---
id: 01M9216RXKKR2SGJDE34PJDH4X
item_id: 01M91AKV7NSDNE44YMYNP7WHWW
created_at: 2026-12-05T02:40:53.282325983Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Approval and Task 0 checkpoint, 2026-12-04.

Approval: the owner approved the Cycle document (revision 5, `100c5d83`), the design (revision 4, `8e2e1c66`) and the plan (revision 4, `c3dbaf9d`), with the rulings named for their eye as written; the named test edits E-1 to E-13; subagent-driven execution, with Sonnet 5.5 at high effort as the implementer and the most capable model for the final review; and implementation. Recorded as the Cycle document's decision 11. The status lines were saved and published: Cycle document revision 6 (`74154555`), design revision 5 (`375f36fc`), plan revision 5 (`933e02f2`); those edits were not independently reviewed.

Notes left on other tickets, as the planning skill's step 9 asks: vh-wahys, Cycle 02 (vh-s86v0), Cycle 04 (vh-r0fxr) and Cycle 05 (vh-j4qek), each published. The note for Cycle 06 (vh-eqzn3) is not posted yet. It met another session's comment on that ticket at the same moment, and was refused with `recovery_required` and nothing written. The refusal left its own operation `01M91RQN8D3F6V0635CXWC8A32` (`submit_comment`, `created`, not live), which neither `operation resume` nor the original request clears. The abandon is with the owner; the note goes again after it.

Task 0: main had not moved (`origin/main` `cb3721d7`, merged during planning at `9abc4f72`; no rebase). A read-only check of the design's 34 Baseline Facts and about 125 cited lines found none wrong and nine a few lines off. It listed the E-8 sites (32 `TicketFilter` literals, one of them production) and the E-9 sites (58 full literals, nine production), and mapped them to the SSH targets `mutation_remote`, `comment_publication` and `cli_remote`, which is R-22's set. It found one more assertion of the blocked order, logged as E-14 for Task 7, and confirmed the test filters (two library paths need a `repository::` prefix). Rulings X-1 to X-4 and the pre-flight scan are in the execution ledger, `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md` (`b649dace`). The ticket's status is `in_progress`.

No build or test has run yet. Next: Task 1, the reader and the owned keys.