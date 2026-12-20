---
id: 01MA9SNH938MHDE6Q6GZHYJY2Y
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-20T13:18:49.255831544Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Final Build at `a0f5b1fa` (decision 25): `suite=ci` 50615079372 green on all four platforms; `suite=regression` 50615081947 green on both Linux runners and on every Windows and macOS partition but one each: on Windows `quality2_f11_fences_older_refresh`, a third case of vh-qvz7e's promotion family, and on macOS `a_save_banners_resume_waits_while_locked`, vh-tpds8's race, failing all three tries.

Owner decisions in chat, 2026-12-20: (27) the Windows case joins vh-qvz7e and its Windows-only retry entry (`08b85025`); (28) the macOS case closes as known under vh-tpds8, a stated departure from K-16, with vh-tpds8's priority raised; (29) the review is approved, and the closes of this ticket and the seven folded tickets are prepared, each preview shown to the owner before it runs. The folded tickets carry comments naming their evidence; vh-nnt39 stays open for Cycle 06. Status `done`.