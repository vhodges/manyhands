---
id: 01M90RVNHPGMGWGDDGMQKZQ8YN
item_id: 01M90D98FFCP5BR6S9QRAFWG80
created_at: 2026-12-04T14:55:56.115061878Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
**Implementation started (2026-12-04).** The owner approved the implementation plan (`c4294c88`) with every owner question answered as recommended, and authorized implementation, subagent-driven. Status saved `in_progress`.

- Base: `origin/main` `54e47e5c` (0.2.2), merged into the ticket branch (already up to date), never rebased.
- Execution ledger: `docs/plans/2026-12-04-front-matter-metadata-execution.md` on this branch (`c8bf6321`): the Task 0 sweep for tests the change could break (none outside the named edits), and the pre-flight scan with its rulings.
- Implementers: the `cycle-implementer` agent (Sonnet 5.5, high effort); a task review after each task; a final whole-branch review on the most capable model.

## Tasks

1. Canonical metadata patch and owned keys.
2. An empty patch carried through every write, after pinning today's request digests (E-3, E-7).
3. Ticket writes.
4. Document writes.
5. Comment writes and the receipt proof (begins with a design checkpoint on comment re-entry).
6. CLI `metadata` input (E-1, E-6).
7. Library filter (E-2).
8. CLI `--metadata` filter and `Metadata:` lines in show (E-4, E-5).
9. RFCs and skills; the design updated for P-1–P-3.
10. Review-ready: gates, the fast tier, the SSH targets `mutation_remote`, `comment_publication` and `cli_remote`, and the final review.

Each "Required outcomes" row of the design and the test that proves it are listed in the plan's "Plan Self-Review" table (plan `c4294c88`).