---
id: 01MA9SEMCZZ051DS6A5K58Y2F9
item_id: 01MA4A4R6896D4H9XE0PJTA1ZK
created_at: 2026-12-20T13:15:03.589129024Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Fixed by Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), closing with it: path identity (macOS's `/var` and `/private/var`) through `path_identity` in the product and `canonical_temp_dir()` in the tests, Settings' Manage button truncating a long path, and macOS's single causes (Task 6). Every failure listed here passes on macOS in the final Build runs at `a0f5b1fa` on its branch (`suite=ci` 50615079372, `suite=regression` 50615081947). The one macOS failure there, `lock_gates_tests::a_save_banners_resume_waits_while_locked`, was not among them: it is a desktop race now tracked as vh-tpds8.