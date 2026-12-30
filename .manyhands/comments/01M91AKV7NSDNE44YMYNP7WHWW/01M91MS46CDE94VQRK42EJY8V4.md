---
id: 01M91MS46CDE94VQRK42EJY8V4
item_id: 01M91AKV7NSDNE44YMYNP7WHWW
created_at: 2026-12-04T23:03:43.093395473Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-04: the Cycle document, design and implementation plan are drafted, reviewed and ready for the owner's approval. Nothing has been built or run; no cargo command ran.

Base: `origin/main` `cb3721d7` merged into this branch at `9abc4f72` (a merge, not a rebase; published). Cycle 03 (vh-fz92n) runs in parallel in another session; its branch had no code at `cb3721d7`.

Documents (managed documents, each published with `item sync`): Cycle document `01M91FPHCKQM6MVAS5NRE3A181` (`docs/Cycles/wave-07-cycle-01-ticket-fields.md`) at `100c5d83` (revision 5); design `01M91GF6ENP0AAKAXJM6HA4HW8` (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-design.md`) at `8e2e1c66` (revision 4); plan `01M91GF75ZJ25RDTCM4644PCZW` (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-implementation.md`) at `c3dbaf9d` (revision 4).

Owner decisions (Cycle document, 2026-12-04): 1 blocked work ordered as ready work; 2 `invalid_worker` covers the worker record, valid only as a pair; 3 the desktop's gap until Cycle 02 accepted; 4 `--queue` with `--no-queue` (and the assignee pair) a usage error; 5 managed documents; 6 `ticket list --ready/--blocked` keep the list order without `--order`; 7 `--priority` takes one to ten ASCII digits; 8 an empty filter list is no condition, `--queue ""` matches nothing; 9 human `show` prints the three fields for tickets only; 10 an older build writing to a migrated index is a known limit with an `index rebuild` note.

Reviews: round 1, two independent reviews (Cycle document revision 2, design and plan revision 1) (source and feasibility 0 Blocking, 5 Important, 12 Minor; contract and consistency 1 Blocking, 11 Important, 15 Minor); round 2, a scoped re-review with an adversarial look at replay, re-entry and the read paths (1 Blocking, 2 Important, 14 Minor); round 3, a scoped re-review (0 Blocking, 1 Important, 9 Minor). The edits that answered round 3 (Cycle document revision 5, design and plan revision 4) have not been independently reviewed. Every finding was checked against the source before it was applied.

Open questions: none beyond the approval asks. Proposed execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the final review.