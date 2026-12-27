---
id: 01M94YFX03B6Q5XVWPKQ5VJWTB
item_id: 01M91AM397WJBTKNPQ4TMS3ZZ5
created_at: 2026-12-06T05:51:10.243177088Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, Wave 07 Cycle 04 (factory definitions), 2026-12-05. Base: origin/main bf58dbc1 merged into this branch at ced86d39 (merged, not rebased; pushed). The branch is now at bff67a99, after Cycle 02's note. No build or test was run in planning.

Documents, as managed documents, each published on its own document branch, status draft at revision 4: Cycle document 01M945PFB20KABZHQ30V1YM6B1 (docs/Cycles/wave-07-cycle-04-factory-definitions.md, 20eebdbe), design 01M945PG5NWN0HHTX3QEBZ5SES (docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-design.md, bd0ad754), implementation plan 01M945PH05C73TJBRCYTXQCH6Z (docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-implementation.md, e04a9556).

Owner decisions 1 to 15 (2026-12-05), recorded in the Cycle document: one approved version per file; a write over a waiting file approves nothing; the agent reads use the local primary, marked published; unknown keys make a file invalid; a new code, pull_request_mode; workflow keys other than queues edited by hand; one Cycle; factory approve by digest, unconfirmed and pinned by a test; an unreadable registration marks the rest incomplete; the agent reads check neither checkout nor mode; two clones of a hub are one source when identical; a stopped write is finished by its retry; coverage only grows without approval; operation resume answers original_request_required; a hub turning pull-request keeps its approved coverage.

Review rounds: revision 1, source and feasibility (1 Blocking, 8 Important, 12 Minor) and contract and consistency (2 Blocking, 20 Important, 10 Minor); revision 2, scoped re-review (0 Blocking, 6 Important, 12 Minor) and adversarial (1 Blocking, 7 Important, 9 Minor); revision 3, a round-3 re-review with an adversarial lens (1 Blocking, 9 Important, 7 Minor). Every finding was checked against the source or its authority before it was applied.

Revision 4 is not independently reviewed. The third round again found a blocker in the definition write's recovery, so revision 4 stops rewriting that mechanism: design Part D states it as required outcomes W1 to W10, plan Task 6 is test-first with a design checkpoint on the most capable model, and no registry migration is allowed (design R-47).

Shared with Cycle 02 (vh-s86v0): the definitions' queues join Cycle 02's queue suggestions, wired by whichever Cycle runs ticket close second, each checking origin/main immediately before its close after telling the other session, which holds its own check until that close is done. The desktop ACTION_WORDS row for the new operation is Cycle 04's alone.

Open questions: none. Proposed execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for Task 6's design checkpoint and the final review. Awaiting the owner's approval of the documents and the named test edits (E-1 to E-26), the execution method, and authorization to implement.