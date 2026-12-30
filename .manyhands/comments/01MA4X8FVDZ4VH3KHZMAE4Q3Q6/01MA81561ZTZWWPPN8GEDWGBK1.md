---
id: 01MA81561ZTZWWPPN8GEDWGBK1
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T20:51:13.178709965Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 10 done, 2026-12-19 (`cf9efef6`): AGENTS.md's "Where a new test goes" now says how a test makes and compares temporary roots (`canonical_temp_dir()`, `fs::canonicalize`), that product code compares libgit2 paths only through `path_identity` (the scan enforces it), how a test whose subject a platform lacks is gated (with the owner's OK), and the two local reproductions of Windows' and macOS's classes on Linux; the area table gains rows for `src/repository/path_identity*` and `.gitattributes`. Review (Sonnet): approved. Next: Build `suite=ci` on all platforms for the lints (with the owner's approval), then the regression evidence.