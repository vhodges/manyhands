---
id: 01MA9SC5EXM83D1M3SQWPKB05M
item_id: 01MA9GHJYRSAMQ1DHQXCZFNBH2
created_at: 2026-12-20T13:13:42.546909176Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
A fifth test of the same kind, from the final Build `suite=regression platforms=all` of Wave 08 Cycle 04 (run 50615081947, at `a0f5b1fa`): `document_promotion`'s `quality2_f11_fences_older_refresh` on Windows failed in 58.6 s with "isolated child or watchdog failure" after observations `2110 0 0`, `1`, `3`, `7 0`, `9 0`, `10`, `11`, the same signature as `quality2_f11_does_not_adopt_reclaimed_owner`. It failed the same way in the pre-Cycle inventory run 50365398322 (57.7 s), and passed in the filtered run 50514040905 (31.6 s) and in Build run 50577753475.

Owner decision in chat, 2026-12-20 (Cycle 04's decision 27): it joins this ticket and its Windows-only retry entry (`.config/nextest.toml`, commit `08b85025` on the Cycle 04 branch).