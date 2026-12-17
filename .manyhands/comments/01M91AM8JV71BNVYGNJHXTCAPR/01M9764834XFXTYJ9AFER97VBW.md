---
id: 01M9764834XFXTYJ9AFER97VBW
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-07T02:43:24.217164826Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 05 (vh-j4qek), whose documents the owner approved on 2026-12-06 (Cycle 05 decision 8) and whose implementation the owner then authorized (decision 9). Cycle 05 builds the guard and the approval check as library functions; calling them, and the store behind them, are this Cycle's. Cycle 05's Cycle document (`docs/Cycles/wave-07-cycle-05-guard-and-approval-check.md`, document 01M967SK60272SECG4R0XMZ0Y1, not yet promoted) lists nine obligations under "Explicit Exclusions And Downstream Obligations". Obligations 1 to 8 fall on this Cycle; obligation 9 falls on Cycle 07 with it. Plan against them as written there:

1. Records: record every commit newly seen from the remote before either check runs; record as factory-published exactly a pass's `new_commits` and the factory's own commits; record each run's start status, write-once; implement Cycle 05's `FactoryRecords` trait (its K-17) over them.
2. The guard's inputs: the given refs, the worker's refs exactly as listed, the run's window from the dispatcher's clock, the known item IDs (refreshed after the last poll, plus persisted unpublished passes) and `FactoryIdentity::worker(<worker>)`.
3. Publish the worker record before the run, so that the given commit S is published.
4. The clone: full depth, opened with `Repository::open`, never `git gc` or `git maintenance` in it, and no grafts, shallow, replace refs, alternates or commit-graph files; quarantine refs outside `refs/remotes/` and outside the ticket and document branch namespaces.
5. Hold the repository's lock from the guard through recording, adoption and publication.
6. Publish nothing from a refused run; publish exactly `GuardPass.refs`; persist a pass before adopting a new ticket's branch, and publish from the persisted pass after a restart.
7. The close: poll, then hold the lock from the approval check through the close, check the commit the close's preview names and the primary it will merge with, and abandon or re-check if the close's synchronization moves either.
8. First-seen order is for wake-up conditions only; the approval check does not read it.

The signatures (`guard`, `GuardInput`, `GuardPass`, `approval_check`, `ApprovalInput`, `FactoryRecords`, `FactoryIdentity`) are in Cycle 05's design, Parts B, C and E (document 01M967SMAK6TGK2GFHE5EBN1R8). Cycle 05 is not implemented yet: re-check them against main when this Cycle is planned.