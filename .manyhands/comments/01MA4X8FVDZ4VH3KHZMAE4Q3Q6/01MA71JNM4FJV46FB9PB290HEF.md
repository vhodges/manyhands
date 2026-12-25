---
id: 01MA71JNM4FJV46FB9PB290HEF
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T11:39:20.607942185Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint 5, 2026-12-19: planning done; the documents are ready for the owner's approval. Base: main `6921dafe`, which the branch was created from and holds (merged, never rebased); the branch's own commits are the Build change (`f3944d5a`, `012670a4`) and Manyhands checkpoints.

Documents at revision 4: Cycle document `01MA5ZT0P1M3854PWEG1SER5AB` at `45a771d8`, design `01MA5ZTKNNTJEG2HECFFY37SVC` at `f3064fed`, plan `01MA5ZV6HNXTT8VSQG4KS9K9MC` at `6a480ef3`, each published on its own branch.

Reviews: round 1 at revision 1, source and feasibility 2 Blocking, 6 Important, 12 Minor, and contract and consistency 2 Blocking, 11 Important, 7 Minor; round 2 at revision 2, a scoped re-review with an adversarial brief, 0 Blocking, 9 Important, 6 Minor; round 3 at revision 3, 0 Blocking, 2 Important, 8 Minor. Revision 4's edits (retirement's rule restated as the paths under the common directory the absence checks strip; each converted site keeping its present policy for a registration recorded through a link) have not been independently reviewed; retirement's change goes through a design checkpoint with a fresh reviewer before its code (plan Task 2). Every finding and resolution is in the Cycle document's Review Record.

Owner decision in chat, 2026-12-19: (17) at the end of each of Tasks 1, 2 and 5, the changed module's existing tests run once; everything else between steps stays exact names. Decisions 1 to 16 are recorded in checkpoints 2 to 4.

What ran for planning: the Build change's checks (actionlint, the matrix step locally, `nextest list --partition`), its CI (50331208751, 50363779801), the two inventory dispatches (50331970003, 50365398322), the 235-test `core.autocrlf=true` run and runs A and B on Linux. No code of the Cycle itself has been written or run.

Open at approval: the execution method (the plan proposes subagent-driven implementation, the session driving dispatches, the ledger and runs A and B), and whether to file a follow-on for Windows' verbatim paths in answers.