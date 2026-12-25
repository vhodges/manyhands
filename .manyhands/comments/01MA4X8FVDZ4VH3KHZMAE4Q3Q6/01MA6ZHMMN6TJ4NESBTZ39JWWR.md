---
id: 01MA6ZHMMN6TJ4NESBTZ39JWWR
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T11:03:49.97499625Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint 4, 2026-12-19: the planning documents, as managed documents (decision 12): Cycle document `01MA5ZT0P1M3854PWEG1SER5AB` (docs/Cycles/wave-08-cycle-04-platform-failures.md), design `01MA5ZTKNNTJEG2HECFFY37SVC` and plan `01MA5ZV6HNXTT8VSQG4KS9K9MC` (docs/plans/2026-12-19-wave-08-cycle-04-platform-failures-{design,implementation}.md), each published on its own branch.

Revision 1 (Cycle document `8e403aa7`, design `db26d3c2`, plan `394b71b5`) had two independent reviews. Source and feasibility: 2 Blocking, 6 Important, 12 Minor; the Blocking ones were that comparing two canonical forms would follow a link planted at a stored worktree path (so stored paths are now compared one-sided, design R-13), and that Task 1's commit would fail clippy on unused functions. Contract and consistency: 2 Blocking, 11 Important, 7 Minor; the Blocking ones were whole-suite runs against AGENTS.md's regime without a decision, and review-ready evidence that contradicted itself. Each finding and its resolution is in the Cycle document's Review Record.

Owner decisions in chat, 2026-12-19, from the reviews: (13) runs A and B run once at the final SHA as review-ready evidence, in place of the area's own tests, a departure from AGENTS.md; between steps, exact names only. (14) A Linux x86_64 regression run cut off by its timeout is rerun once with the owner's approval; if cut off again, Build's x86_64 `regression_timeout` becomes 345, which Cycle 06 resets. (15) `factory setup` answers `platform_unsupported` where the factory's lock is unsupported (Windows), as `factory run` does (`src/bin/manyhands-cli/dispatcher.rs:825`); its tests assert that on Windows. (16) The design's named edits to existing tests are approved, with further edits of the same kinds found during the work, each recorded in the ledger; gates still go to the owner at review, and an edit of another kind first.

Also settled from the reviews, within the decisions: the lookups by a vanished path (`read_registration`, `with_transaction`) stay exact, as `registration_removal.rs`'s rule says, since no failure depends on them; the key store's Windows failure is diagnosed by a Windows-only library test, and the CLI's answers stay as they are; vh-vcc7m stays separate (only the hands sandbox's launch is this Cycle's, if vh-pb7rv's cause is there).

Revision 2 (Cycle document `8f589676`, design `eabe1aea`, plan `0307eb5c`) is published; a scoped re-review with an adversarial look at the path rules is running. Nothing is approved yet.