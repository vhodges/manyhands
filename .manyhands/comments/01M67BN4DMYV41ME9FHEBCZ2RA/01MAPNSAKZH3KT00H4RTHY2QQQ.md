---
id: 01MAPNSAKZH3KT00H4RTHY2QQQ
item_id: 01M67BN4DMYV41ME9FHEBCZ2RA
created_at: 2026-12-25T13:21:01.595148272Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. A `conflict resolve` that answers `internal_error` with a durable write and no conflict data now prints `next: manyhands-cli conflict show --repo <root> --operation-id <op>` in human output (`collaboration.rs` `stopped_after_write` plumbs the named operation into `Seen.stopped_after_write`; `human_collaboration.rs` renders it). JSON and `RecoveryActionKind` unchanged; no library change.

Tests added/changed:
- unit `collaboration::tests::only_a_resolve_that_failed_after_writing_a_path_is_marked_stopped_after_write`, `human_collaboration::tests::a_resolve_that_failed_after_writing_points_at_conflict_show`.
- `cli_remote` `c4_conflicts_hand_edit_after_written_paths` (read-only directory after a written path) now expects the `next:` line, then reads `conflict show` -> `retry_resolution`.
- Docs amended: `docs/RFC/cli-contract.md` (conflict resolve note and Known Limit), C4 design Known Limit, wave-03 doc. No separate human-output golden file covers this answer (`cli_v1/conflict_resolve_text.txt` is an unrelated operation_not_found text); the exact stderr is pinned in the cli_remote case instead.

Checks (all via devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check ok; cargo check --all-features ok; clippy --all-targets --all-features -D warnings ok; check-toolchain.sh and check-cli-no-gpui.sh ok; --test e2e 5 passed; --bin manyhands-cli 416 passed; --test cli 557 passed; --lib factory:: 252 passed, 1 ignored; --test cli_remote c4_conflicts_ 10 SSH cases passed. Not run: other cli_remote filters (change touches only conflict resolve output); sandbox_or_skip tests skip in the worker. The change is in src/bin/manyhands-cli/ (not the factory verbs).

Next: review. CI run is for the person who sets merge_approved.

— implementer, Hopper