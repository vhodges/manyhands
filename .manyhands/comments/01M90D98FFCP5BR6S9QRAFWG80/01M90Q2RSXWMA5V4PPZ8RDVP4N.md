---
id: 01M90Q2RSXWMA5V4PPZ8RDVP4N
item_id: 01M90D98FFCP5BR6S9QRAFWG80
created_at: 2026-12-04T14:24:42.409878425Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
**Planning checkpoint 3: design approved, implementation plan drafted and reviewed (2026-12-04).** Base: main `54e47e5c` (0.2.2); the ticket branch has been merged with nothing since, and never rebased. No build or test was run for planning; reviewers read the source only.

## Documents

- Design: `docs/plans/2026-12-04-front-matter-metadata-design.md`, item `01M90FST78CE4J2MCZDAH36FC2`, **approved** by the owner 2026-12-04 (decision 13: "Looks good, approved."), published at `fd9dfb5e`.
- Implementation plan: `docs/plans/2026-12-04-front-matter-metadata-implementation.md`, item `01M90N5HABGPG2FMXQ5XA9T1Z9`, draft, published at `550bb643`. Ten tasks: canonical metadata module; an empty patch carried everywhere with today's digests pinned; ticket, document and comment writes; CLI input; library filter; CLI filter and human show; RFCs and skills; review-ready and close.

## Plan reviews

- Round 1 on `fca1b084`, two independent reviewers. Contract and consistency: 1 Blocking (a "Required outcomes" row without a test), 10 Important, 11 Minor. Source and feasibility: 1 Blocking (Task 7 would have left `dispatch.rs:53` uncompiled), 5 Important, 8 Minor. All applied in `6890c397`.
- Round 2, scoped re-review of `6890c397`: 0 Blocking, 3 Important, 6 Minor. All applied in `550bb643`; those last edits had no independent review.

## Open questions for the owner (in the plan)

1. Approve the named edits E-1–E-7 at the listed sites.
2. Edits to pre-existing tests that keep every assertion's intent are applied and logged as E-n; one that removes, weakens or reverses an assertion stops for the owner; unlisted extra tests are fine.
3. Execution: subagent-driven, implementers on Sonnet 5.5 high, final review on the most capable model.
4. Status words: `in_progress`, then `review_ready`.
5. Approve planning amendments P-1 (a library `Set` of a top-level null is refused), P-2 (`--metadata key=` matches an empty string) and P-3 (human show sorts metadata keys itself).
6. Authorize implementation, separately from approving the plan.

Proposed execution method: subagent-driven.