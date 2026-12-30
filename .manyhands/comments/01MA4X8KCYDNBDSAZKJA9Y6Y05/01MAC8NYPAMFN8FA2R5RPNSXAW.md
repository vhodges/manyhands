---
id: 01MAC8NYPAMFN8FA2R5RPNSXAW
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T12:19:41.041610207Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 4 done (2026-12-21): Build gains a temporary `trial` input, and `scripts/speed-trial.ps1` measures on each platform's runner: two or three builds (today's settings, line tables, and on Windows `rust-lld`), the entry-limit test on D: without and with an 8.3 short name, and a fixed subset of tests under each variant (Windows' temporary directory on C: or D:, 4 or 8 threads; macOS 3 or 6; Linux 4 or 8), the baseline repeated last (commits `d4c9af6e`, `b4fa1452`). Checks: actionlint and the PowerShell parse check clean; the matrix unchanged without `trial`; the subset filters' counts on Linux not zero. Task review approved; three small fixes made before the dispatch (rulings R-E4, R-E5 in the ledger). Next: the trial on all four platforms and the filtered Windows run of vh-qvz7e's five tests, both pre-authorized (decision 14).