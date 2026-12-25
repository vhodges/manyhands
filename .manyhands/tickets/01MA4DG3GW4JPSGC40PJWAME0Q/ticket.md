---
slug: vh-tcnyx
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-25T19:18:38Z
id: 01MA4DG3GW4JPSGC40PJWAME0Q
title: 'Closure checkpoint test fails under load: confirmed_record returns the unsaved record'
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) with the owner's go-ahead on 2026-12-18 (Cycle 03 decisions 3 and 13). Cycle 03's regression profile, `.config/nextest.toml`, retries this test up to twice and names this ticket beside it; the retry entry goes when this is fixed.

`repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint` (`src/repository/closure/checkpoint_tests.rs:1210`, `--lib`) failed once in the 2026-12-09 fast tier and passed alone straight after in 0.44 s; its two records printed alike, so they differed in a field the record's `Debug` leaves out (docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-execution.md:476).

Likely cause: the fixture's `confirmed_record` (`src/repository/closure/checkpoint_tests.rs:1147-1163`) returns the record as built, not as saved. Saving can advance the persisted timestamp, so a later comparison with a reload can differ. vh-7ezxq fixed the same pattern in `Fixture::record` (`4260bc4d`) by reading the record back after `record::save_record`.

Expected: `confirmed_record` hands back the stored record (as `Fixture::record` does), the test passes under load, and its retry entry is removed from `.config/nextest.toml`.