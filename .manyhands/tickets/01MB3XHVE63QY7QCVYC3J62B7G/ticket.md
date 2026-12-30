---
slug: vh-rhqnc
queue: implementation
priority: 10
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-30T20:45:19Z
id: 01MB3XHVE63QY7QCVYC3J62B7G
title: The registry schema test does not list the three tables vh-kx76k and vh-zn1fd added
type: defect
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
The nightly Regression run of 2026-12-30 (run 52754509651, main at b421f0b19) failed one test of 9,197: `repository_enablement` `registry_creates_repository_and_discovery_metadata_schema`. Its `assert_eq!` of the registry's tables (`tests/repository_enablement.rs` 581) lists three tables fewer than the registry makes: `remote_carried_generations`, `remote_conflict_give_ups` and `remote_conflict_written_paths`.

`remote_conflict_give_ups` and `remote_conflict_written_paths` came with vh-kx76k (01M4H33R34Z7C7EEKTY1ZCT950, integrated at f41f747ef on 2026-12-29), and `remote_carried_generations` with vh-zn1fd (01M8EAKJPNER2P0G9MS8V6187N, integrated at 74de2d2b0 the same day). Neither ran this test, which AGENTS.md's "A changed answer" asks of a new registry table (the tests that name a table listed beside it). The night before (run 52532900629, at fd734d79f, before either merged) this test passed. Nothing else failed today: yesterday's two desktop failures pass since vh-5bqdq.

## What to change

1. Add the three names to the expected list in its sorted order, after `registry_migrations` and before `remote_context_states`: `remote_carried_generations`, `remote_conflict_give_ups`, `remote_conflict_written_paths`.
2. Change no product code: the tables are meant to be there.

## Tests

The test by exact name (`--test repository_enablement registry_creates_repository_and_discovery_metadata_schema -- --exact`), then the whole `repository_enablement` target, which is this file's own and not an SSH target. The change touches no `src/factory/` code, so it needs no run outside the factory.