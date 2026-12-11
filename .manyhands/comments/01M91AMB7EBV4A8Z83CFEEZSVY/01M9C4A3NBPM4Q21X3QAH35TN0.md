---
id: 01M9C4A3NBPM4Q21X3QAH35TN0
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-09T00:47:45.259158398Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 06b (vh-ydygm), whose documents the owner approved on 2026-12-08: docs/Cycles/wave-07-cycle-06b-running-and-publishing.md (`01M9BVVSK8RQ1N5RHNAC4R2MWA`) and its design and plan. Nothing has landed yet; names are as planned.

Obligations on this Cycle: the worker host (`WorkerHost`, `WorkerRun`) and the harness (`Harness`) are 06b's public interfaces, with only test implementations there. This Cycle's host runs `prepare_worker` and `pack_worker` (06b's worker side, public) in a fresh sandbox with no network, before the harness and after it, and reports the run's end, the same end at every asking; the harness cannot write `exchange/<worker>/out/run`, which marks the clone as prepared for a run; a `pack_out` after the dispatcher stopped first ends any harness still running for that worker; and the dispatcher's reading of the exchange stays outside any sandbox. `workers/<worker>/build/` and `cache/` survive every run (RFC decision 20); this Cycle says what they hold.

06b's decision 3 (2026-12-08): bounding the returned pack's inflated size and its delta depth before it is indexed (Cycle 05's obligation 9; its decision 19 named the depth) is this Cycle's. 06b bounds the pack file (1 GiB), its object count (1,000,000, from the header) and the ref list (1 MiB, 10,000 lines). Neither bound can be measured before indexing with what the library has today: a pack's entries must be inflated to be walked, and libgit2's packbuilder names delta bases by object ID.

Also: `factory run` starts a worker only when the dispatcher is given a host (`Dispatcher::with_host`), so this Cycle gives `factory run` its host; and Cycle 06c's ticket keeps `--once` and `--until-idle` unavailable until this Cycle can start a worker.