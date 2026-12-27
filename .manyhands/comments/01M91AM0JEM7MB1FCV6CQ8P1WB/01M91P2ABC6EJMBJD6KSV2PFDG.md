---
id: 01M91P2ABC6EJMBJD6KSV2PFDG
item_id: 01M91AM0JEM7MB1FCV6CQ8P1WB
created_at: 2026-12-04T23:26:12.911981151Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-04: the Cycle document, design and implementation plan are drafted at revision 4 and published as managed documents, for the owner's approval. Nothing has been implemented, built for this Cycle or tested.

Base: origin/main cb3721d7 merged into the ticket branch at ef83bebd (merged, not rebased; pushed). The documents: Cycle document docs/Cycles/wave-07-cycle-03-local-only-registrations.md (01M91G3HP4PRB8HNGCWMNCZ2T2, branch at 59b895e5), design docs/plans/2026-12-04-wave-07-cycle-03-local-only-registrations-design.md (01M91G3JD9RBNV49XDQ7Z8KM7V, 354151a2), plan docs/plans/2026-12-04-wave-07-cycle-03-local-only-registrations-implementation.md (01M91G3K51TEP8H78KKF22KPPK, 3a322669).

Owner's decisions (Cycle document): 1, context materialize is a CLI verb over a local branch, in any registration, for tickets and documents; 2, the setting changes only by repo remove and repo enable; 3, close and promote answer publication_off; 4, the desktop skips polling and shows nothing; 5, the design outline and its names approved for drafting; 6, managed documents; 7, context materialize checks only the configuration file of the root; 8, publication off is not a trust boundary, stated as an exclusion; 9, superseded by 10; 10, re-entry of a refused request in an off registration answers publication_off, and a concurrent change of the setting while an operation runs is a known limit (K-10).

Review rounds. Round 1 (revision 1): source and feasibility 0 Blocking, 4 Important, 15 Minor; contract and consistency 1 Blocking, 13 Important, 17 Minor. Round 2 (revision 2): scoped 1 Blocking, 5 Important, 7 Minor; adversarial 2 Blocking, 4 Important, 5 Minor. Round 3 (revision 3): scoped 1 Blocking, 3 Important, 8 Minor; adversarial 1 Blocking, 1 Important, 7 Minor. All applied. Rounds 2 and 3 found blockers in the gate's handling of a setting that changes, so the gate is stated as required outcomes PG1 to PG15 and plan Task 3 is test-first with a design checkpoint; revision 4 has not been independently reviewed.

Open for the owner: approval of the three documents; the named test edits E-1, E-2 and E-4 to E-18 (E-3 withdrawn); the execution method; and authorization to implement. Proposed execution: subagent-driven, Sonnet 5.5 at high effort as implementer, the most capable model for Task 3's design checkpoint and the final review.