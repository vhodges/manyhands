---
id: 01MAC4Q4ERP5RQ6W5SHSG4FEQ6
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T11:10:25.028150542Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, Wave 08 Cycle 06 (2026-12-21). The three planning documents are drafts at revision 4, each a managed document on its own branch, published: the Cycle document `docs/Cycles/wave-08-cycle-06-faster-build-runs.md` (01MAB7XR73TMAHSTBYQ4TFA6GS, `8e162be8`), the design `docs/plans/2026-12-20-wave-08-cycle-06-faster-build-runs-design.md` (01MAB7XT5WFJE0RHF7H9SSW1KW, `3bee6f79`) and the implementation plan `docs/plans/2026-12-20-wave-08-cycle-06-faster-build-runs-implementation.md` (01MAB7XW4GJ8MY54SRWGBVMQVN, `c17351db`).

Base: planned against main `6e7bfed2`. This ticket's branch had main merged in (`9e100b19`), a merge, never a rebase, and was pushed. No build, test or workflow was run for the plan; the research read the logs and JUnit files of Builds 50681487190, 50615081947, 50681504717 and 50577753475 and the four Regression runs.

Where the time goes (Build 50681487190, the smaller set): Windows' jobs 35 to 63 minutes, half of it compiling (15 to 27 minutes) and the rest tests that keep all 4 threads busy, three to four times slower than Linux's; macOS 41 to 49, its tests at Linux's speed; Linux x86_64 141.5 of its 165-minute timeout and aarch64 136.6, each the whole suite in one job. Defender is already off on the Windows image; the tests' temporary directory is on C: as the 8.3 alias `RUNNER~1`, while D: is the fast disk.

Owner decisions (2026-12-20 and 2026-12-21, Cycle document decisions 1 to 15): the whole Build run is the target, Linux split into jobs too (2); Windows' temporary directory on D: through an 8.3 short alias, the long path only if D: cannot make one (3); Build-only compile settings measured, no shared archive or dependency cache (4); timeouts twice the slowest measured job, rounded up to 5, at most 345 (5), from both a set run and a whole run (6); the entry-limit tests start first unless D: brings them down (7); managed documents (8); dispatches pre-authorized (9), their reach being the plan's listed runs (14); Defender, a Dev Drive and Git's settings settled without a run (10); the SSH harness prints a failed case's panic location everywhere and its message only in the output-privacy targets after a probe check (11); hang bounds and numeric observations allowed as test edits (12); vh-qvz7e closes when its five tests pass first time in the whole final run (13); the end-state evidence is the final runs' commit, with later changes limited (15).

Reviews: round 1, source and feasibility, 1 Blocking, 13 Important, 16 Minor; round 1, contract and consistency, 2 Blocking, 16 Important, 21 Minor; round 2, scoped re-review, 1 Blocking, 3 Important, 17 Minor; round 3, scoped re-review, 0 Blocking, 1 Important, 14 Minor. All settled in the documents; revision 4's edits (round 3's fixes) have not been independently reviewed.

Open: the execution method, chosen at approval; subagent-driven is proposed, as in Cycle 05. Then approval of the documents and authorization of implementation.