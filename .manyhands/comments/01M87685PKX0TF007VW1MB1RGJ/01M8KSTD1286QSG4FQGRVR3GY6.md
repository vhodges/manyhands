---
id: 01M8KSTD1286QSG4FQGRVR3GY6
item_id: 01M87685PKX0TF007VW1MB1RGJ
created_at: 2026-11-29T14:02:39.890889587Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-11-29 (Wave 06 Cycle 06, desktop for pull-request mode).

Base: origin/main 05b73b56 merged into this ticket branch at af80f5bb (merged, not rebased; published). No build or test was run for this Cycle. The only cargo runs were the main checkout's CLI, for the document writes and publications.

Documents, each a managed document on its own branch, published: Cycle document 01M8KMM4E2ZGKEJF7D7ZAC49W3 (docs/Cycles/wave-06-cycle-06-desktop-for-pull-request-mode.md), design 01M8KMM519F4H41S5QCETPHNM8 (docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-design.md), plan 01M8KMM5MEX59762M3RSZWQYV9 (docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-implementation.md). Revision 4 at e3b6c28b, edefb3b0 and 824a9513 (draft).

Owner decisions so far (2026-11-29): 1, `repo inspect`'s listing of outstanding links is deferred to a follow-on ticket (amends Cycle 04 decision 12); 2, no arrival rows in the desktop; 3, vh-fk279 is folded into this Cycle; 4, changing an enabled repository's mode or forge stays out of the desktop; 5, the design outline was approved for drafting as one Cycle, repository side first; 6, managed documents.

Review rounds: round 1 on revision 1, source and feasibility 2 Blocking, 9 Important, 13 Minor; contract, consistency and completeness 1 Blocking, 14 Important, 21 Minor. Each finding was checked against the source or its authority and applied in revision 2. Round 2 on revision 2: a scoped re-review 1 Blocking, 4 Important, 12 Minor, and an adversarial round 1 Blocking, 6 Important, 8 Minor, applied in revision 3. Round 3 on revision 3: a scoped re-review with an adversarial look, 1 Blocking, 5 Important, 10 Minor, applied in revision 4. All three rounds found blockers in the same mechanism, the desktop's scattered treatment of a request as a lifecycle (answers kept, lock, resume, resend), so it is stated as required outcomes LP1 to LP11 (design Part K) with a test-first sweep at Task 6a, an end-to-end test per new verb and a source scan, and it was not rewritten again. Revision 4 has not been independently reviewed.

Rulings for the owner's eye: R-11 (the checkout warning is a row state that hides "N to share"), R-13 and R-34 (a closing ticket offers Withdraw in a pull-request repository and keeps Close ticket in a direct one), R-18 and R-19 (the outcome and title words, and "Approve…"), R-33 (the setup's link is offered from the row, since the Add sheet closes when the add succeeds), R-35 (a departure from the desktop RFC's "MUST enumerate the entire branch's effects" for the pull-request paths), R-41 (a refused pull-request add is said in the sheet, which stays open, and in Activity), R-42 (a resend after a restart is rebuilt from the row's verb; a withdraw stopped before its reservation row is resent as a close, K-11).

Open questions: none blocking. Approval asks: the documents, the named test edits E-1 to E-11 and E-5b, the execution method and implementation, each separately.

Proposed execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for Task 6a's checkpoint check and the final review.