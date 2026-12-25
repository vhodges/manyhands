---
id: 01MA9SH49Y3VBDQD4DMRBZKGEQ
item_id: 01MA4SHT9GWH3SFFQEKRE8FF61
created_at: 2026-12-20T13:16:25.786765792Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Fixed by Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), closing with it (Task 8): the confirm test waits for the close to end before asserting focus, and since the review it asserts that focus lands on the item area. It passes on both Linux runners in Build 50577753475 and in the final Build runs at `a0f5b1fa` on its branch (`suite=ci` 50615079372, `suite=regression` 50615081947).