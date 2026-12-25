---
id: 01M994TRPVMAPGN0S74SZHWNRP
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-07T20:58:55.639943881Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-07 (Task 10). The ticket branch is at `a2fd2811`, with main `a48a9cef` merged in, and `git merge-tree --write-tree HEAD origin/main` is clean. The code is `fc563743..f4b8f0c1`: the guard and the approval check in `src/factory/{guard,approval,history,merge,paths,identity}.rs`, and the iterative comment-thread readers (decision 18). The execution ledger is `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md` at `703a42c5`.

Reviews, all on the most capable model:

- Security review (Task 9): 1 Critical, 3 Important, 8 Minor. All were fixed or decided (decisions 17 to 19), and the fixes were re-reviewed.
- Final whole-branch review: 0 Critical, 2 Important, 10 Minor. The Important ones were the documents predating the security review, and one libgit2 history walk per published stop in `check_tip`.
- One fix wave (`f4b8f0c1`, 14 items), then a scoped re-review: all addressed, 0 Critical, 0 Important, 6 Minor. The Minors are deferred as D-39 to D-44.

Gates:

- Static gates: clean on the merged tree.
- Fast tier on `255c2815`: 6,968 passed. The four known desktop scheduler flakes failed under load and passed when rerun alone.
- `comment_publication` SSH target: 41 SSH cases passed. No target in AGENTS.md's table changed; it was run because the comment-thread rewrite changed code that comment publication runs.
- After the fix wave: `--lib factory::` passed, 69 tests.
- Native CI: not dispatched. It runs after merge, and only on the owner's dispatch.

Owner decisions 10 to 21 were made during execution. Rulings X-1 to X-17, P-1 to P-16 and the parked findings are in the ledger. Decision 21 filed three follow-up tickets: vh-0jn8r (name interning in K-14's special-file comparison), vh-bctbr (`validate_context` quadratic in comment depth) and vh-yh1jn (`comment list` indentation).

The documents:

- The Cycle document is at revision 9 (`f40df3ac`): decisions 20 and 21, K-14 and K-18, the acceptance evidence A1 to A12, and the review rows.
- The design's Amendments In Execution are at `7c07dcf8`.
- The RFC and PRD are amended at `61f7a6c2` and `255c2815`. The PRD is at 0.4; its status line records the owner's approval at closure.
- The update notes on Cycles 06 (vh-eqzn3) and 07 (vh-pwd36) are added.

Next: the owner's review. After approval comes `ticket close`, which merges the branch. Then the Cycle document, design and plan are promoted, and Cycle 05 is ticked in the Wave 07 document.