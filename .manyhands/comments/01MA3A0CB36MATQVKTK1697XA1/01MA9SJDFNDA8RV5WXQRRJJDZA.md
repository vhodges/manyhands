---
id: 01MA9SJDFNDA8RV5WXQRRJJDZA
item_id: 01MA3A0CB36MATQVKTK1697XA1
created_at: 2026-12-20T13:17:07.532950113Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Fixed by Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), closing with it (Task 9): the toolchain step has `id: toolchain`, and the later steps run only when `steps.toolchain.outcome == 'success'` (nine in build.yml, three in regression.yml); actionlint is clean, and healthy runs are unaffected, as in the final Build runs at `a0f5b1fa` on its branch (`suite=ci` 50615079372, `suite=regression` 50615081947).