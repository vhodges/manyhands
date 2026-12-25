---
id: 01MA9SF8BC5FP6T60N72F79AMF
item_id: 01MA39ZZCB5C87J410J1F0J6V0
created_at: 2026-12-20T13:15:23.958970441Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Fixed by Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), closing with it: retirement compares the common directory libgit2 reports with its stored root through `path_identity` (one-sided) and builds its paths on the stored root, so Windows' `C:/` and verbatim `\\?\C:\` spellings agree. The end-to-end journeys pass on Windows in Build `suite=ci` 50575378301 and in the final Build runs at `a0f5b1fa` on its branch (`suite=ci` 50615079372, `suite=regression` 50615081947).