---
id: 01M9C9Y1EKK7KAXBH3DJE205WS
item_id: 01M998ZXJGAAEKNPAT1NB1WRF9
created_at: 2026-12-09T02:25:49.230401496Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 1 to 4 done, 2026-12-08: the library pieces the dispatcher needs. Each was reviewed against its brief and spec; ledger: docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md (`b07c0f02`, pushed).

- Task 1 (`303161d8..49f667bc`): the test seam for publication, six `#[cfg(test)]` places in the transport and `RemoteWorld`; 3 tests. Review clean, 8 Minor.
- Task 2 (`ce8b337b..b55f655c`): `SyncBinding::factory` and `factory_item_sync`, a synchronization that never merges and answers `merge_required`, with its own digest and the cancel then resend; E-4 applied; 3 new tests and 6 pre-existing ones over E-4. Review clean, 7 Minor. A branch behind its published copy answers `already_applied`, as an ordinary item sync does.
- Task 3 (`47e232ca..39136bff`): `write_worker_record` and `adopt_context`; 4 tests. One fix round: a resend now reads the ticket's file at the branch tip, so a person's edit made after an interrupted write is refused, not committed as the dispatcher's.
- Task 4 (`f86e1433..e02785e4`): `prepare_bring_in` and `apply_bring_in`, the dispatcher's own merges as item sync makes them; 7 tests. One fix round: an interrupted move is finished by libgit2's status against the result, so symlinks and filtered files no longer stop it.

Every test ran by exact name, red against a stub first; check, fmt and clippy clean after each task. No whole target, fast tier or SSH tier has run (Task 13). Minor findings are parked in the ledger for the final review.