---
slug: vh-0jn8r
id: 01M98Y30QK41H4GXC8513H7SV5
title: The guard's special-file comparison costs time in proportion to name length
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The factory's guard (Wave 07 Cycle 05, vh-j4qek) compares a new commit's special files (`.gitmodules`, `.gitattributes` by special fold) with its parents' through interned per-tree projections, and each compared name counts toward K-3's tree entries in all (Cycle 05 decision 10). But a compared name's cost grows with the name's length: the projections hold names as `Vec<u8>` keys in `BTreeMap`s (`Specials::holds` and `common` in `src/factory/guard.rs`), and each lookup compares keys byte by byte.

Measured by the Task 6 reviewer's micro-benchmark: about 58 ns per counted name at 8 bytes, 0.98 microseconds at 4,000 bytes and 21 microseconds at 65,000 bytes (libgit2's name cap). At the 20,000,000-entry bound that is about 18 s with worker-made trees (names up to 4,096 bytes) and 6 to 7 minutes with two published commits holding names near 65,000 bytes, with the repository lock held.

Expected: the comparison's time bounded by K-3's counts, independent of name length. Fix: intern names to integer IDs when projections are built (each distinct tree's name bytes are already counted by validation), so comparisons are on integers; no new bound (within decision 10).

Evidence: parked finding P-6-1 in the Wave 07 Cycle 05 execution ledger (`docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md`, vh-j4qek); Task 6 fix round 5's re-review. Found 2026-12-07; parked at the fix loop's cap because it fails closed and nothing in Cycle 05 builds on it. Should land before Cycle 06 calls the guard on real runs.