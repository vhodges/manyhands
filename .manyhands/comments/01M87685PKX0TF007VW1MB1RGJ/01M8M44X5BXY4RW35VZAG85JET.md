---
id: 01M8M44X5BXY4RW35VZAG85JET
item_id: 01M87685PKX0TF007VW1MB1RGJ
created_at: 2026-11-29T17:02:55.43812331Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 0 checkpoint, 2026-11-29 (start of execution). Ledger: `docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-execution.md`, committed at `169479bf` and published.

Base: `origin/main` `05b73b56` was already merged at planning; vh-fk279's close then moved main to `4d5590d7` (its ticket file and comment only), merged into the ticket branch at `864fc2bb` with no conflicts. No source changed since the documents' baseline `af80f5bb` (`git diff --stat` of src, tests, schemas, skills, .agents, docs/RFC, Cargo files and .github is empty).

Step 2: 247 citations of design Baseline Facts 1 to 27 re-checked by a read-only agent: 244 hold, 2 moved (Fact 6's `NAMES`, Fact 23's `apply_prepare`), none missing. One claim changed: Fact 12 says a pull-request close today shows "Nothing was merged into <primary>", which holds for Activity, but the dialog says "Merged into <primary>" once the close reports `publishing`. The design's step order (R-38) already fixes that; Tasks 7, 8 and 11 pin it (Ruling 0-1).

Steps 3 to 5: U-4 settled (the workspace pushes the mode to the item pane beside the primary's name, from Task 5, Ruling 0-2); U-8 settled (the worker retries only `busy`; other stops come back as the add's answer and Activity's recovery actions; Task 4's rows follow, Ruling 0-3); E-1's five missing commands named. The premise sweep adds named edits E-12 to E-17, each additive under the owner's test-edit approval: E-15 broadens two "only a removal drops a schedule" assertions to include a first-time setup's cancel that unregistered its repository, which the design makes `gone` (Ruling 0-4). Module paths confirmed or corrected in the ledger. No CI list changes.

Pre-flight scan: consistent, with two rulings: Task 6a's tables are drafted by an agent and copied into the ledger by the orchestrator, then checked by a fresh Opus 5.5 reviewer (P-1); Task 14 cites a test keeping `.agents/skills/` equal to `skills/` that does not exist, so both copies are edited and grepped (P-2).

No build or test has run yet. Next: Task 1, the primary's name.