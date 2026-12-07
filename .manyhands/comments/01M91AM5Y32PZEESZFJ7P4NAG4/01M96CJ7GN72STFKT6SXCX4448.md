---
id: 01M96CJ7GN72STFKT6SXCX4448
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-06T19:16:21.185263634Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, Wave 07 Cycle 05 (vh-j4qek). Three draft documents, managed and published, each at revision 3: Cycle document 01M967SK60272SECG4R0XMZ0Y1 (docs/Cycles/wave-07-cycle-05-guard-and-approval-check.md, fba1e3d3), design 01M967SMAK6TGK2GFHE5EBN1R8 (docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-design.md, 2249f251) and plan 01M967SNG0AHFBB202NQJX61R6 (docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md, 225ebd50). Planned against origin/main b56e4bc6, which holds Cycle 04 (merged at f0ad4531). This ticket's branch is still at 10a04096; plan Task 0 merges main into it (merge, never rebase). No build or test was run.

Owner's decisions, 2026-12-06: (1) the guard judges paths on the net result and also checks every new commit's ticket files; (2) step 4 merges file by file with libgit2's file merge, no attributes, no renames, any conflict voids; (3) 'set' and 'later' read by history, any person's status change that is not an ancestor of the approval revokes it; (4) the documents written from the outline and its twelve rules; (5) an 'ours' merge is the agent's change and refused under .manyhands/; (6) the close's own merge is checked, a conflict between T and the primary voids the approval; (7) the hardening refusals: malformed trees, bounds, S published and T descending from it, every ticket file in every new commit, new tickets without reserved fields, unknown IDs for new comments and documents.

Reviews: revision 1 had three independent reviews (source and feasibility 2 Blocking, 7 Important, 8 Minor; contract and consistency 0 Blocking, 9 Important, 10 Minor; adversarial 1 Blocking, 7 Important, 8 Minor). Revision 2 had a scoped re-review (0 Blocking, 10 Important, 9 Minor) and an adversarial round (0 Blocking, 6 Important, 12 Minor). Every finding was checked against the source or its authority before it was applied. Revision 3 applies the second round and has not been independently reviewed. The bounds drew findings in both rounds, so they are stated as required outcomes and plan Task 3 is test-first with a design checkpoint.

Open: the owner's approval of the three documents, of the named test edits (none are planned), of the execution method (subagent-driven recommended) and of implementation. Library only, no CLI change, no SSH case; the gate is the static gates and the fast tier. Eight obligations on Cycle 06 are listed in the Cycle document.