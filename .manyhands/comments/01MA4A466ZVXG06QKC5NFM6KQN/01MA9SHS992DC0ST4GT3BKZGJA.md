---
id: 01MA9SHS992DC0ST4GT3BKZGJA
item_id: 01MA4A466ZVXG06QKC5NFM6KQN
created_at: 2026-12-20T13:16:47.037575273Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Fixed by Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), closing with it (Task 8): the cause was in the product. The factory's harness and sign-in launches now close inherited descriptors above 2 before bubblewrap starts (`close_range`, falling back to the descriptor listing on any error), and the descriptor test plants its own above 100. Both tests pass on both Linux runners in Build 50577753475 and in the final Build runs at `a0f5b1fa` on its branch (`suite=ci` 50615079372, `suite=regression` 50615081947).