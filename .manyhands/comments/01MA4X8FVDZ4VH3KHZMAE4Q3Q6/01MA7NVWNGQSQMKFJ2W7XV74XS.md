---
id: 01MA7NVWNGQSQMKFJ2W7XV74XS
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T17:33:55.082531345Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 7's known items done, 2026-12-19 (`5d0824bb`, `6b4e1ca3`, `de2d0b5b`): `factory setup` stops with `platform_unsupported` where the factory's lock is unsupported (decision 15), its four tests asserting that on Windows; a Windows-only diagnostic of the CLI's key-store failure (R-8), to run in the next Windows filtered run; the Windows-only nextest timeout for the six entry-limit tests (decision 9); and `is_committed` compared through Git's checkout filter (decision 19), with a test that sets `core.autocrlf=true` in its own clone and failed first. Task review (Sonnet): approved.

Filtered run 50514040905 (Tasks 1 to 4, `315bdbdc`): macOS passed 794 of 796; the two failures are Task 6's two items, which came after that commit (the case-folding test, now gated, and the `SIGXFSZ` test, now fixed). Linux x86_64 passed. The Linux aarch64 job was stopped by a runner shutdown before its build finished (infrastructure). Windows is still running.