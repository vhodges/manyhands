---
id: 01M9R24TCPCQ3DMAZ51JD7QZN5
item_id: 01M98Y320YWRV7NWKMAR3STDR8
created_at: 2026-12-13T16:00:33.464768183Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: 437bebbc (main merged in).

Plan:
1. Test (committed): a 20,000-deep reply chain under a comment with a missing parent, plus a sibling at level 2; asserts all are dropped and that problems keep the current order (level by level, source order within a level).
2. Replace the rescanning `loop` in `validate_context` (src/canonical.rs) with one level-by-level walk from the invalid comments over a parent-to-children map: linear time, same problem order.

Acceptance: linear time -> the 20,000-chain test finishes in debug (quadratic took ~30 s in release); unchanged behavior -> existing canonical_foundation cases plus the order assertions.

— implementer, implementer, Hopper
