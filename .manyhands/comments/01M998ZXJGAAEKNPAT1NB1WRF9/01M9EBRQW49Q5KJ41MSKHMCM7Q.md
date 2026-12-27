---
id: 01M9EBRQW49Q5KJ41MSKHMCM7Q
item_id: 01M998ZXJGAAEKNPAT1NB1WRF9
created_at: 2026-12-09T21:36:21.606452769Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. All 14 tasks of the implementation plan are done and the ticket's status is `review`. The ticket branch `manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9` is at deb5633c and pushed; origin/main (2910dadd) is merged and `git merge-tree --write-tree HEAD origin/main` is clean.

What it builds: the dispatcher now runs workers on tickets and publishes their work. That covers the test seam, the factory's synchronization that never merges, the worker record and adoption, bringing commits in, the store's runs and owed writes, and the exchange's packs and refusals. It also covers the worker host and harness interfaces, every step of a run in the tick (the guard, flags, parks, letting go, publication) and restart. No worker runs in production before Cycle 07.

Tasks 11 to 13 since the last checkpoint: restart (`each_step_finishes_once`, 32 rows; a stopped synchronization's first answer is now recorded with the owed write, so a restart finishes it as K-12 says); the end-to-end test `implement_refuse_and_park` (A11) and the amendments D-1 to D-5 in the RFCs, the PRD and the CLI contract; the final whole-branch review on the most capable model, with a security lens on the seam, the exchange and the publication: ready to merge, no Critical or Important finding, 10 Minors, of which one fix wave took six, a scoped re-review found them addressed, and three text corrections followed without independent review.

Gates at 0485a862: static gates clean. The fast tier with --no-fail-fast passed 6,928 and failed 4 in 2 h 16 min. The 4 are the desktop scheduler tests known to fail under load, and they pass alone. All 31 acceptance tests passed. Each of the 11 SSH-harness targets ran once: 1,534 cases, all passed, in 1 h 41 min. Native CI was not dispatched; it runs after merge with your approval.

Documents updated and published: the Cycle document (revision 6: acceptance results, decision 6, Known Limits and an obligation on Cycle 07 found in execution, the Review Record's execution rows) and the design (Amendments In Execution). The execution ledger on the branch, docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md, holds every ruling, review and test run.

Known Limits found in execution: a run that creates a ticket while its assigned ticket's file is on the primary is flagged (decision 6, follow-up vh-a094c); an I/O error in the dispatcher's own clone during the guard flags the ticket; a host that keeps failing to start begins runs each tick until a person acts; a wall clock stepping back across a restart can flag a ticket; a refused run's pack has no aggregate disk bound until Cycle 06c and 07; the exchange's folders are checked by path then used by path (now an obligation on Cycle 07).

Waiting for your review. After approval: status `done`, then `ticket close` (I'll show its preview first), then `poll once` and the promotes of the three Cycle documents and the Wave 07 document, each previewed first.