---
id: 01M9DMX0PH3NPJ8V4FF0SWEYQT
item_id: 01M998ZXJGAAEKNPAT1NB1WRF9
created_at: 2026-12-09T14:56:49.246089374Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint: Tasks 8, 9 and 10 of the implementation plan are complete, each test-first with a design checkpoint on the most capable model, a task review and its fix rounds; the ticket branch is at 7d4af474 and pushed.

Task 8 (b8105b72..990e1540): runs in the tick per K-9 and everything before a run: `Publisher: Polls` with `ServicePolls`, `Dispatcher::with_host`, `src/factory/run.rs` (`pay_owed`, `advance`, `begin`, the rows `(begin)`, `holding`, `started` and the park of a run with no pass), K-12's answers, R-27's recording, the lock before every send, R-10's wait and R-25's stop with runs in flight, and the six new event kinds (E-3). Tables `the_tick_with_runs` (12 rows) and `before_a_run` (28 rows). Two fix rounds.

Task 9 (00473479..f5e44778): after a run, the checks and letting go: `src/factory/run/after.rs` with the rows `running`, `returned` (the exchange, the guard's one call with the workflow of the tick's approved read), `refused` (the flag and its notice), `letting_go` and `release` runs; comment IDs recorded per ticket; `run:` notices told and forgotten in order. Tables `after_a_run_checks` and `letting_go` (16 rows). Two fix rounds; the review's Important finding was that the guard could judge with a workflow fetched mid-tick that no one had approved, now fixed and pinned by a row.

Task 10 (202a9995..8bbc1764): after a run, publishing: `src/factory/run/passed.rs` with the rows `passed` (adoption of new tickets, bring-in of the worker's tip, the published ticket branch and the primary), `integrated` (new tickets first, then the ticket's branch, at most four sendings of a branch a tick, `delete_run_refs` after the last), `parked` and `published`. Table `after_a_run_publishes` (34 rows); `after_a_run_checks` now 18 rows run to their real end. Two fix rounds; the reviewers found no publication path for refused or unguarded work.

Owner decision 6 (2026-12-09): the guard refuses a run's new tickets when the assigned ticket's file is on the primary; recorded as a Known Limit of this Cycle, with the follow-up ticket vh-a094c.

Known Limits to add to the Cycle document at review-ready: decision 6; an I/O error reading the dispatcher's own clone during the guard flags the ticket (ruling 9-14 withdrawn, R-26 as written); a host that keeps failing to start begins one or two runs per tick for each of its workers until a person acts.

Tests run between tasks, by exact name only: the five `factory::run_tests` tables, the 7 pre-existing `factory::dispatcher_tests` tests (none edited), and the records tests each task touched; static gates clean at every commit. The fast tier and SSH targets run once at review-ready. Next: Task 11 (restart), Task 12 (end-to-end test and amendments), Task 13 (gates, final review, review-ready).