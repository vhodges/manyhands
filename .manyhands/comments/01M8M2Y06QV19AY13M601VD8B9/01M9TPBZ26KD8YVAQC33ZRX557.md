---
id: 01M9TPBZ26KD8YVAQC33ZRX557
item_id: 01M8M2Y06QV19AY13M601VD8B9
created_at: 2026-12-14T16:32:27.996285455Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review finding addressed (commit "fix: repo inspect degrades its pull request list when a linked item file is inaccessible"). `outstanding_pull_requests` failing with `RepositoryInaccessible` now leaves `pull_requests` empty with the problem `pull_requests_unreadable`, like `RecoveryRequired` and `InternalError`; other refusals (busy, index unavailable) still propagate. `show_item` is unchanged.

Evidence (Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`):
- New regression `--test read_items repo_inspect_with_an_unreadable_linked_item_file_lists_none_and_says_so`: ok, and it fails without the fix (inspect returned `RepositoryInaccessible`). It does not skip here (permissions bind). It asserts show_item still refuses, inspect still returns, the list is empty with exactly `pull_requests_unreadable`, and the list returns once the mode is restored.
- `--test read_items repo_inspect_`: 2 passed (with the table-driven outstanding-rule test).
- Whole-tree static gates: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean.
- Not rerun: the other tests from my earlier comment; only `admin.rs` (one match arm) and one new test changed. SSH tier: none selected. No sandbox tests involved.

Next: re-review. Follow-up for a person to file: the desktop repository view listing these links.

— implementer, implementer, Hamilton
