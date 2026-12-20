---
id: 01MA8PVAR6SG55BDCN7VEY8KWN
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-20T03:10:19.333680793Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 7d done (`46b15c5a`, decision 22): `repository::keys::user_home()` gives the home as `std::env::home_dir()` does on Windows (`USERPROFILE`, then the profile API) and as before elsewhere; the key store and the CLI's three home lookups use it; the R-8 diagnostic is now the Windows regression test. With it, Task 9 fix round 3 (`a205fa6b`) gates the last Windows lint. Review (Sonnet): approved. Linux: fmt, clippy, the desktop release lint, the scan, `keys::storage`, `key_storage`, `cli keys::` and the dispatcher tests pass. Windows has yet to confirm the nine key-verb tests and the lint.