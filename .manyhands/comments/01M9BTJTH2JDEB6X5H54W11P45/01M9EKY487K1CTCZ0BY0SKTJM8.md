---
id: 01M9EKY487K1CTCZ0BY0SKTJM8
item_id: 01M9BTJTH2JDEB6X5H54W11P45
created_at: 2026-12-09T23:59:06.781707648Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, Wave 07 Cycle 06c, 2026-12-09.

Base: origin/main 88d0d891 merged into this ticket branch at fb503ec0 (a merge, not a rebase); main has since moved only by a screenshot (c21a5394). No build or test was run. Item operations used a manyhands-cli built from main 88d0d891.

Documents, as managed documents on their own branches, published, status draft, revision 4: the Cycle document 01M9EESP3AJB4BPG6EDZWS4T8D (docs/Cycles/wave-07-cycle-06c-closing-notices-and-rails.md) at 9113fb70; the design 01M9EESQ6H3GSYV4ZNS4WB0FCH (docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-design.md) at 780365b2; the plan 01M9EESR9XYFW1A0HMA9MP23J8 (docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-implementation.md) at fcfc7f75, Tasks 0 to 17.

Owner decisions, 2026-12-09:
1. One Cycle, not split into 06c and 06d.
2. factory clear is a request in the store that the dispatcher carries out.
3. A hand-back (void approval, refused close) writes no status.
4. A close is judged by its effect; its transient stops are sent again under the same request ID.
5. The rails count runs that reached the host; a worker whose host fails to start twice backs off; a ticket its run closed is never stuck.
6. The worker record is removed before a factory close.
7. A conflict park clears only when the branch holds the run's kept work; closed and deleted-branch parks clear in the store only.

Review: round 1 (source and feasibility, contract and consistency, adversarial) 7 Blocking, 34 Important, 34 Minor; round 2 (scoped and adversarial) 4 Blocking, 12 Important, 20 Minor; round 3 (scoped with an adversarial lens) 1 Blocking, 6 Important, 9 Minor. The close's stops (K-1, K-13) and the clear (K-10) are stated as tables of required outcomes, with Tasks 1, 2, 7 and 10 test-first with design checkpoints. Revision 4, which answers round 3, has not been independently reviewed.

Agreed with the Cycle 07 planning session: WorkerRun::end(&mut self, grace), defined here (whichever of 06c and 07 lands second adds the trait implementation for 07's host); RunEnd::RateLimited, reported by 07b's host; the factory.toml keys run_timeout_minutes, max_runs and rate_limit_backoff_minutes are this Cycle's; Cycle 07 makes --once and --until-idle available in the CLI (or whichever lands second). The Wave 07 document's 06b boxes were ticked (86c8b4cd).

Open for the owner: approval of the documents, the named test edits E-1 to E-16, and the consent change for the factory's close (Part B, R-5); the execution method (proposed: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the design checkpoints of Tasks 1, 2, 7 and 10 and for the final review); authorization to implement.