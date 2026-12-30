---
id: 01M9C1SR78CGWYVPRSQJSZEXS6
item_id: 01M998ZXJGAAEKNPAT1NB1WRF9
created_at: 2026-12-09T00:03:40.085446225Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-08. Base: `origin/main` `2910dadd` merged into this branch as `caee8b3c` (merged, not rebased; pushed). No build or test was run.

Owner's decisions: 1, two Cycles: this one runs workers, checks and publishes their work, flags and parks; Cycle 06c (vh-0z35y, `01M9BTJTH2JDEB6X5H54W11P45`, filed today) closes, notifies, applies the rails and clears. 2, parks keep the work aside: the dispatcher merges for itself and publishes with a synchronization that never merges, so no Manyhands conflict is left in its clone, and other tickets carry on. 3, the returned pack's inflated size and delta depth are Cycle 07's (Cycle 05's decision 19); this Cycle bounds the files and the object count.

Documents, managed, revision 4: Cycle document `01M9BVVSK8RQ1N5RHNAC4R2MWA` (docs/Cycles/wave-07-cycle-06b-running-and-publishing.md, `1b7499ff`), design `01M9BVVTMGMB0VY7R7PMWK3D4V` (`b11c30cf`), plan `01M9BVVVP71N8A4AKQYTPXCRSQ` (`59c87489`), 14 tasks (0 to 13), each published on its document branch.

Reviews: revision 1, three reviews (source 3 Blocking, 13 Important, 15 Minor; contract 3, 18, 27; adversarial 3, 12, 12); revision 2, a scoped and an adversarial re-review (1, 7, 15 and 3, 8, 10); revision 3, a scoped re-review with an adversarial lens (3, 8, 19). Each finding was checked against the source before it was applied. Revision 4 has had no independent review; Tasks 8 to 11, the run mechanics, are test-first with a design checkpoint on each table.

The main changes the reviews made: runs advance at every tick and restart is the first tick; the published branch and primary are brought in before the worker record is written; a worker that fails or dies is a failed run whose work is still checked; a stopped synchronization is cancelled and sent once more, then paid, and published again with a new request; letting go follows the RFC's rules; every answer a run's calls can give has one effect (K-12).

Waiting for the owner: approval of the three documents, of the named edits E-1 to E-4 (the migration lists, the event kinds' test helper, four `SyncBinding` literals), the execution method (proposed: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the design checkpoints and the final review), and the authorization of implementation. At approval: this ticket's body is rewritten to its scope, Cycle 08 gains Cycle 06c as a dependency, Cycles 06c and 07 get notes with their obligations, and the Wave 07 document's section is split.