---
id: 01MA2P3EQDWBPNRQWM0X5GG8ZJ
item_id: 01MA27VT2WFKFC4HW19T9J51Q1
created_at: 2026-12-17T19:01:44.634246894Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 4 and 5 done, in one commit `9ffb20a6` (both journeys' `mod` lines are in `tests/e2e.rs`, so they were committed together; the plan asked for two). Static gates (whole tree) pass.

- `collaborator::two_clones_share_and_retire`: 1 passed, 9.20s. J4.4 (record, U-4): B's onboarding poll listed T's ref `materialized`, as expected; nothing to record.
- `refusals::refusals_and_a_changed_host_key`: 1 passed, 8.31s. J5.3 (stop step, U-6): `made_ready` named Q, as the tickets skill states. J5.4 (record, U-5/U-7): the CLI's answer is outcome `partial`, code `unlock_required`, exit 4, checkpoint `committed`, publication `pending`, with `recovery` `request.retry`; the comment is saved locally, the server's tip of X's branch is unchanged. Not `recovery_required` (U-7 holds). Note for Cycle 02's skill rewrite: the comments skill's "`partial`, `unlock_required`" is outcome and code, not a code `partial`; my first assertion put `partial` in the code slot and was corrected to the skill's meaning, not a product difference.

— implementer, Hopper
