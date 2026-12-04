---
id: 01M90WFV3D7VHS019SQKE72XP2
item_id: 01M90D98FFCP5BR6S9QRAFWG80
created_at: 2026-12-04T15:59:12.935448672Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
**Checkpoint: Tasks 1–5 done, the library writes (2026-12-04).** Ticket and document create and save, and comment add, apply a `metadata` patch in the library. Execution ledger: `docs/plans/2026-12-04-front-matter-metadata-execution.md` on this branch (`3ecad044`).

- Task 1 `06dc4dff`: `canonical::metadata` (owned keys, check, conversion, apply, digest text); 5 unit tests.
- Task 2 `542fa83f`, `74d258dd`: today's request digests pinned first, then an empty patch carried through every write (E-3 and E-7 at exactly the listed sites); the digests are unchanged.
- Task 3 `d882f50d`: ticket writes; 11 new tests (local_authoring, mutation_relationships, mutation_replay).
- Task 4 `debf3697`: document writes; 13 new tests.
- Task 5 `4c56daaa`: comment writes and the receipt proof; 8 new tests. Its design checkpoint passed: a comment add stopped before its checkpoint is finished by a retry of the same request, with one checkpoint.

Each task was reviewed (tasks 3–5 on Opus): no Critical or Important findings; 12 Minor ones are carried to the final review. Tests run were only the ones each task named, by exact name, plus the digest characterization test, check, clippy and fmt; no SSH target and no tier has run yet (they run once at review-ready).

Rulings recorded in the ledger: the desktop gate runs `--features desktop` without `--all-targets` (the desktop test targets need `desktop-test-support`, and the all-features gate covers them); and a comment retry that finds an already committed checkpoint with other extra keys answers `recovery_required`, exactly as a different body does today, so recovery is unchanged in kind (the design's outcome row is corrected in Task 9).

Next: Tasks 6–8, the CLI input, the list filter and human show.