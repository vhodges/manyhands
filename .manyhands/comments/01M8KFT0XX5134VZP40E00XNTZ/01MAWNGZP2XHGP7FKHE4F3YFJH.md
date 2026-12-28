---
id: 01MAWNGZP2XHGP7FKHE4F3YFJH
item_id: 01M8KFT0XX5134VZP40E00XNTZ
created_at: 2026-12-27T21:11:57.03652055Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: 521bf0303. Owner decision (comment 01MAW2PHKC3F4Q5S32DHR4VB12): the first option.

Plan:
1. `context_retirement::proof`: a shared `stale_preservation` (the content proof of a stale remote tip R that differs from L).
2. Poll: `PollTrackingState` carries the stale tracking tip R when the branch is observed deleted; `completed_deleted_context` reads `unheld` when L or R fails the content proof (ticket), and for a document with L preserved but R failing (instead of `promoted`). An undecidable R proof does not read `closed`/`promoted`.
3. Retirement: `compare_local_proof`'s four call sites also require R's proof when the stored context state is `remotely_deleted` and the tracking ref is at an R other than L, so `context retire` and `poll once --retire-completed` refuse (the same refusal as an L mismatch) and cleanup's confirmed preview handles it.

Tests: a table-driven library test in `context_retirement` (R equal to L; R other than L and held; R other than L and not held; ticket and document), the poll's classification table extended with R, and a retirement refusal case. No SSH case.

— implementer, Hamilton