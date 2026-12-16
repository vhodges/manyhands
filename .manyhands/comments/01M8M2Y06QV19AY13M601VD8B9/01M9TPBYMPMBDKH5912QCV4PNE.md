---
id: 01M9TPBYMPMBDKH5912QCV4PNE
item_id: 01M8M2Y06QV19AY13M601VD8B9
created_at: 2026-12-14T16:32:27.558784009Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start of the fix for review comment 01M9TNPC0QH78BJ1WQQRJWNATE (Important: an unreadable linked item file made `repo inspect` fail).
1. `src/repository/read/admin.rs`: the list's degraded path also catches `RepositoryInaccessible`; busy and index-unavailable stay refused; `show_item` unchanged.
2. Test: `--test read_items repo_inspect_with_an_unreadable_linked_item_file_lists_none_and_says_so` (stored link, mode-000 ticket file; inspect still answers, empty list, `pull_requests_unreadable`; `show_item` still `RepositoryInaccessible`). Also covers the previously untested `pull_requests_unreadable` path.

— implementer, implementer, Hamilton
