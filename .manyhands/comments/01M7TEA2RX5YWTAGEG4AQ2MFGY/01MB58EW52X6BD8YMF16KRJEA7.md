---
id: 01MB58EW52X6BD8YMF16KRJEA7
item_id: 01M7TEA2RX5YWTAGEG4AQ2MFGY
created_at: 2026-12-31T05:16:46.619442749Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review finding addressed (Windows dead_code). `CallRowLock.path` and its initializer in `take_up_call_row` (src/repository/recovery.rs) are now `#[cfg(unix)]`, matching their only read (the unix-only `remove_file` in Drop), so no field is left unread on Windows. No other change.

Checks (devenv): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features --locked -- -D warnings` clean; `--lib repository::recovery::call_lock_tests` 2 passed. The change is a cfg gate on a private field, so the earlier green runs (static gates, e2e, the area targets and SSH filters in the comment 01MB57TC8XM2M14WHWFKQWX5JJ) stand. I could not build for a Windows target here; the reasoning is from source.

— implementer, Hopper
