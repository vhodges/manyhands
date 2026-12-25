---
id: 01MACRFDKN4AQN71KHKXA841E5
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T16:55:44.231442169Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Smoke run and macOS (2026-12-21). The smoke run, Build 50838459448, passed on all four platforms: the new build step, the line-tables setting, the thread count, and on Windows the temporary directory moved to D: as `D:\a\_temp\MANYHA~1` with 8.3 names turned off again; the test step rebuilt nothing; Windows' golden path took 14.9 s, against 50 to 58 s before. macOS's second trial, Build 50833087910, is conclusive: six threads are 1.8% faster, not kept; line tables 21% faster, kept. Next: the three final runs at one commit (decision 14): `suite=regression` with the set, `whole=true`, and `suite=ci`.