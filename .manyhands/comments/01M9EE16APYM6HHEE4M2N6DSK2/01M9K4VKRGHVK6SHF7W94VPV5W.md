---
id: 01M9K4VKRGHVK6SHF7W94VPV5W
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-11T18:11:48.215226433Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-11: the Cycle 07b documents are drafted and reviewed, at revision 4, ready for the owner's approval. Nothing has been built or run.

Base: origin/main 6a8734a8 merged into this branch as 99e58670 (merged, not rebased; published).

Documents (managed documents, each on its own branch, published): Cycle document 01M9JY3DV8BSM0BKMG35XHZYMT (docs/Cycles/wave-07-cycle-07b-harnesses-and-logins.md, revision 4 at 10939956), design 01M9JY3F2ZCGX00VFHNJ9HHV68 (docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-design.md, fd4f4bd5), plan 01M9JY3GAA3RG15C8VSV8H8RV4 (docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md, c49303b7).

Owner decisions 1 to 16 (2026-12-11): Claude's login is a long-lived token from claude setup-token (1); OpenCode's is exported and imported (2); a rate limit is the harness's own words on a failed exit (3), read from its own error event, never for a run the host ended (10); home sources named in factory.toml (4); Codex by device code, auth.json shared (5), accepted with repair (11); factory check adds harness and login checks, definition and key checks move to Cycle 08 (6); a table may adjust a built-in (7); the real run is Claude Code on a local scratch repository over ssh://localhost (8); the design outline (9); the run's login redacted from its log (12); factory login reuses existing result codes (13); regex as a direct dependency (14); no safety net for forged rate limits (15); a refused login is a Known Limit, cleared with factory login and factory clear (16).

Reviews: round 1, three reviews of revision 1 (source 2 Blocking, 8 Important, 13 Minor; contract 2 Blocking, 17 Important, 19 Minor, 8 owner questions; adversarial 3 Blocking, 9 Important, 16 Minor); round 2, a scoped (4 Important, 14 Minor) and an adversarial (1 Blocking, 6 Important, 6 Minor) re-review of revision 2; round 3, a focused re-review of revision 3 (1 Blocking, 3 Important, 7 Minor). Each finding was checked before it was applied. The token's hand-over to the sandbox drew a finding in all three rounds, so it is now a table of required outcomes, test-first with a design checkpoint (plan Task 4). Revision 4 has not been independently reviewed.

Open questions: none. Proposed execution: subagent-driven, Sonnet 5.5 at high effort as implementer, the most capable model for Task 4's and Task 6's design checkpoints and the final review. The owner runs U-1 (the three sign-in programs to their first prompt, Task 6) and the real run's sign-in and host approval (Task 10).