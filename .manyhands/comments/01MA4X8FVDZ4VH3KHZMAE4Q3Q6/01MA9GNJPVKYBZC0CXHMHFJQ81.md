---
id: 01MA9GNJPVKYBZC0CXHMHFJQ81
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-20T10:41:34.059811433Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Owner decisions in chat, 2026-12-20: (23) the seven remaining flakes get three tickets, each with retry entries in the regression profile (`c64f6977`): vh-qvz7e, Windows' four deadline-bound tests, for Cycle 06 and retried on Windows only; vh-tpds8, the desktop save-follow-up race behind the two banner tests; vh-3sb0p, the factory's imported-login row on Linux aarch64. (24) The save race is a follow-on. (25) The final Build `suite=ci` and `suite=regression` on all platforms at the final head are approved. (26) The gate list and the `retirement_f2_` split are approved.

At `6cd8af54`, before the retry entries (configuration only), with the factory stopped: the static gates, the end-to-end journeys and the desktop release lint pass; run A: only 16 of vh-w0nd1's failures; run B: 9,030 of 9,030. Next: the final Build runs once this head's CI is green.