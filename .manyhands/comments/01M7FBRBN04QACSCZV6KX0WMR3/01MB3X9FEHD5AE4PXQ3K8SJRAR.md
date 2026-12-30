---
id: 01MB3X9FEHD5AE4PXQ3K8SJRAR
item_id: 01M7FBRBN04QACSCZV6KX0WMR3
created_at: 2026-12-30T16:42:22.737874579Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented (commit ede3c3e01; I skipped a separate start comment, so this one gives plan and evidence together).

What changed. Each entry of a close or promote preview's `changes` now has `added_lines` and `removed_lines`, from the same base-to-result diff (`diff_tree_to_tree` + a patch per delta in `promotion/observe.rs`). A binary file has both null. A type change (file to symlink) has no line diff in libgit2, so the old blob's lines count as removed and the new blob's as added (a binary side gives null). Counts live on `PromotionPathChange.lines`, so the close and promote previews both carry them. Digest: unchanged, the counts follow from the two trees whose entries it already binds (no change needed).

Decision on `unheld`: those entries carry no counts. I added a new DTO, `LifecycleChangedFileDto`, for the preview's `changes`, and left `LifecyclePathChangeDto` as the type of the `unheld` lists, so the cleanup and pull-request schemas and goldens are untouched and the primary-lacks list has no counts (the primary-lacks diff is a different comparison, not the one the close merges).

Contract: `schemas/v1/lifecycle_preview.schema.json` requires both fields (integer >= 0, or null). Goldens regenerated: `cli_v1/{ticket_close,document_promote}_preview.json` and `mutation_v1/` ones (written by the `prepare_ready` SSH cases). `docs/RFC/cli-contract.md` (the promote/close row) says it is an addition within v1. Desktop: each file row draws `+N −M` (none for a binary file); `docs/design/05-sheets-and-dialogs.md` "As built" note updated; confirm.rs module doc updated.

Tests written: `repository::promotion::observe::tests::change_evidence_counts_lines_per_file` (one table: added, deleted, modified, binary, type change); `desktop::view::lifecycle::confirm_tests::a_file_row_has_its_line_counts_and_a_binary_file_none` and the extended `the_summary_lists_every_changed_path_with_its_tag` (a real ticket's rows carry counts, a binary file's has none).

Checks (all via devenv, `MANYHANDS_REQUIRE_SANDBOX=0`): fmt --check, clippy --all-targets --all-features -D warnings, desktop release clippy, check-toolchain.sh, check-cli-no-gpui.sh: clean. Tests: `--lib repository::promotion` 261, `repository::closure` 310, `repository::mutation` 239 passed; `--test mutation_contract` 54, `mutation_replay` 433, `mutation_confirmation` 193, `read_contract` 76, `cli` 564, `e2e` 5 (run with --all-features rather than as CI runs it), `--bin manyhands desktop::view::lifecycle` 147 passed; SSH targets `document_promotion` 78, `ticket_closure` 77, `cli_remote` `_close` 40 and `_promote` 20, `mutation_remote` `_close` 178, `_promote` 143, `c5_made_ready_` 27, `d5_progress_a_closure` 1 passed. `--bin manyhands-cli`: 420 passed, 1 failed: `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window` (fails at once, also alone; it concerns the login window's quit handling, which this change does not touch; I did not run it on main, so please confirm outside the factory). Sandbox tests (`sandbox_or_skip`) skipped inside the worker. `src/bin/manyhands-cli/` was not changed, so no outside-the-factory run is owed for that; `src/factory/` is untouched.

Not run: `mutation_remote` and `cli_remote` cases of areas other than closure/promotion; the nightly regression.

Next: review, then CI after the dispatcher publishes.

— implementer, Hopper