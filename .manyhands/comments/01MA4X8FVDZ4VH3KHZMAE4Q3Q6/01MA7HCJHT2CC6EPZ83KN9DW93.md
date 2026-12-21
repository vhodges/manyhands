---
id: 01MA7HCJHT2CC6EPZ83KN9DW93
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T16:15:38.738081425Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 3 done, 2026-12-19 (`de2fe453`; the ledger has the detail): test support makes its roots under `canonical_temp_dir()` (E-1 to E-5, E-7 to E-12, E-27; the desktop `LIKE` queries bind the platform separator). Run B's 26 path failures pass by exact name with `TMPDIR` through a symlink; the changed helpers' other users pass without it; run B's three extra failures (E-27) were all the tests' own raw paths, with no product finding. Task review (Sonnet): approved; a redundant `#![allow(dead_code)]` in the new support file goes in Task 9. Next: Task 4, line endings and `core.autocrlf=true`, then the first filtered run on Windows and macOS (to be approved by the owner).