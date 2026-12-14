---
id: 01M9CEJF8KMGHYED88J0HBDRZ2
item_id: 01M998ZXJGAAEKNPAT1NB1WRF9
created_at: 2026-12-09T03:46:53.109542331Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 5 to 7 done, 2026-12-08: the store, the exchange and the worker's side. Ledger: docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md (pushed).

- Task 5 (`56233aae..6db942f0`): the `runs` migration (run progress and owed writes), its writers and readers, and choosing around unended runs; E-1 and E-2 applied. One fix round: a run is unended until its step is `ended` (its end is set at `returned`). Ruling 5-1: the factory conditions' baseline counts only runs whose harness ran.
- Task 6 (`604f7ddd..200d0db9`): the exchange, with the defensive read and quarantine refs. One fix round: the indexed pack header is the checked one. Ruling 6-1: a failure on the dispatcher's own side (I/O, a stale lock) waits and is told, and only what the worker returned flags the ticket.
- Task 7 (`7f8ecda2..931cdf08`): the worker host, run and harness interfaces, `prepare_worker` and `pack_worker` (public, for Cycle 07), and the test host and fake harness. Review clean.

Every test ran by exact name, red first; gates clean after each task. Next: Tasks 8 to 10, the runs in the tick, each test-first with a design checkpoint on its tables.