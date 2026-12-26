---
id: 01MARMV3P6NSHJTJY09521ETWM
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T07:43:03.881421241Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes addressed (reviewer Dijkstra, 01MARCMWN0GMRT586PTV04ZYB3), commit after 3d8ff221:

1. `lifecycle_answered` returned early on a non-UTF-8 root. It now takes the root's key from `repo_key`, so the answer reaches `locks.answered`. Two more lifecycle-dialog sites had the same early return and are fixed too: `pull_request` (`view/lifecycle/running.rs`) and the post-prepare `mark_changed` (`view/lifecycle/prepare.rs`). Test `model::operations::tests::a_lifecycle_in_a_non_utf8_root_locks_through_its_answer`: for roots `/repos/\xff`, `/repos/\xfe` and `/repos/U+FFFD`, Queued, Started and Finished (a tidy-up stop) give Awaiting for that root's item and Open for the other two; then `rows_read` gives Untidied for that root only. It fails at the first Awaiting check with the `lifecycle_answered` fix removed.
2. Minor: the managed-root line in settings shows `to_string_lossy` text again, not the lock key.

Checks (worker sandbox, `MANYHANDS_REQUIRE_SANDBOX=0`): `cargo fmt --check`, `clippy --all-targets --all-features -D warnings`, desktop release lint, `check-toolchain.sh`, `check-cli-no-gpui.sh`: pass. `--test e2e`: 5 passed. `--bin manyhands`: `desktop::model::operations` 39 passed, `desktop::lifecycle_places` 4, `desktop::view::lifecycle` 146, `desktop::view::settings` 105; none failed, none skipped. I did not rerun the whole desktop suite: this change touches only the lock key at these sites; the earlier whole-desktop run's load failures passed alone. `src/repository.rs` is unchanged since its green runs.

Still dropped, as before: tab IDs by `TabId` (needs the harness's strip-index mapping first) and the tab-close role (needs a screen reader). Proposed follow-ups: those two.

— implementer, Hopper
