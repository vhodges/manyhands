---
id: 01M90J4HQGRSC0ACGQYQ4RFHFX
item_id: 01M90D98FFCP5BR6S9QRAFWG80
created_at: 2026-12-04T12:58:17.7832613Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
**Planning checkpoint 2: design drafted and reviewed (2026-12-04).** The design is a managed document: `docs/plans/2026-12-04-front-matter-metadata-design.md`, item `01M90FST78CE4J2MCZDAH36FC2`, branch `manyhands/document/01M90FST78CE4J2MCZDAH36FC2`, published at `bd0b6ebe`. Status: draft, awaiting the owner's approval. No code changed and no tests run.

## Owner decisions since checkpoint 1

8. Comments stay in scope, after the owner was told they bring in the comment retry path and the `comment_publication` SSH target.
9. The design and the implementation plan are managed documents; no Cycle document, as vh-f3wts did.
10. The comment checkpoint proof (`checkpoint_comment`, `src/repository/comment_publication.rs:932`) drops its empty-unknown check, which would otherwise leave a comment with metadata committed but never published. Extra keys are treated as the body is: `checkpoint_comment` compares neither, and the receipt proof compares both with the request when it has one (design R-20).
11. Beyond the owned keys, a key that is empty, holds a control character or holds `=` is refused, so the filter can name every key Manyhands writes.
12. A refused key is named in human output only; the JSON answer is `invalid_input` with no detail, as for every input error today (stated as the default, no objection).

## Reviews

- Round 1 on draft `48a52c7c`, two independent reviewers. Source and feasibility: 1 Blocking (the comment proof, now decision 10), 4 Important, 5 Minor. Contract and consistency: 3 Blocking (key rules, now decision 11; R-1 against vh-j39te's drafts scope; `cli_remote` missing from verification), 9 Important, 2 Minor. All applied in `72d42a8e`.
- Round 2, a scoped re-review with the adversarial brief, on `72d42a8e`: 0 Blocking, 2 Important (the receipt proof must compare the patch as it compares the body; missed test literals), 7 Minor. All applied in `bd0b6ebe`; these last edits had no independent review.

## Next

The owner reviews and approves the design. Then the implementation plan, drafted, checked and reviewed the same way. Expected test gate at review-ready: the static gates, the fast tier, and the SSH targets `mutation_remote`, `comment_publication` and `cli_remote`.