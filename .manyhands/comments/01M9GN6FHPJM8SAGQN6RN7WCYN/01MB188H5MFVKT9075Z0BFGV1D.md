---
id: 01MB188H5MFVKT9075Z0BFGV1D
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T15:56:22.603895889Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Option 1, with these additions.

1. First report what the stopped cleanup holds in the factory's clone today: whether `poll once` answers busy and whether writes on other tickets answer recovery_required, as the recovery skill says of a close stopped at its cleanup after it reserved the remote. The verb must release whatever it holds. Also check whether a new request can already replace this record (`supersedable` in `src/repository/closure/record.rs` includes `remote_context_changed`), and use that if it ends the close cleanly.
2. The verb ends a cleanup-only stop only when the primary's publication is proven, as it does now.
3. Its answer, the notice and the docs name the commits on the ticket's published branch that main doesn't have (most likely a comment added while the close ran), and say how to bring them in: a new ticket, or a merge by hand. Nothing deletes them.
4. Say how the leftover local branch and worktree in the factory's clone go away afterwards (`context retire`, if it accepts them), or that they stay, with a test.