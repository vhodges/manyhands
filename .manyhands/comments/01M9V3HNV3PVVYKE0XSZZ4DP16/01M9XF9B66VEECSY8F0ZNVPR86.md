---
id: 01M9XF9B66VEECSY8F0ZNVPR86
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T18:26:25.799709892Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, review-ready. I took the owner's answers (comment 01M9X5T9ST8E5PDWAPDD5WB7F3: 1 yes, 2 yes, 3 "probably a new field", 4 nothing remembers, 5 unchanged, 6 yes).

What changed
- Domain (`src/repository/remote/sync.rs`, `integration/prepare.rs`): new `SynchronizationSettings::publish_past_primary_conflict`, set by `item sync`, `comment add`, resume and conflict-continue (`MERGING`) and left off for the factory sync, lifecycle children and the library default. When the Primary stage of a Context target conflicts, `integrate_divergence` records the step as applied with no change (as for an already-integrated incoming), installs no conflict, and reports the sorted conflicted paths through a new default method `SynchronizationObserver::primary_merge_skipped`. Context-stage conflicts, `repo sync` and `refuse_divergence` are unchanged; R-30's closure refusal still applies.
- Answer: a new data type `primary_merge_conflict` (`{type, paths}`) for item sync / operation resume, and a required nullable `primary_merge_conflict` in comment add's data (so every comment golden gains `null`). Choice of "new field" per the owner. For item sync the warning takes the place of a pull request link, which the next sync gives; noted in the RFC.
- Human output: a note line; comment text gains `Primary merge conflict: none`.
- Schemas: `schemas/v1/primary_merge_conflict.schema.json`, `comment_mutation.schema.json`; golden `item_sync_primary_merge_conflict`; RFC amendments in `git-workflow-and-conflict-recovery.md` and `cli-contract.md`.

Tests (new)
- `--lib repository::remote::sync::tests::publishing_past_a_primary_conflict` (2 tests): conflict stops without the setting, is passed over with it (head unchanged, clean state, applied step), clean merge and Context-stage conflict unchanged.
- `--lib repository::mutation::bind::sync::tests::a_branch_that_conflicts_with_the_primary_is_published_with_a_warning`: local-remote world, `item sync` then a second sync (warns again), and `comment add`.
- The one SSH case: `c4_merging_context_merged_then_primary_conflicts` pinned the old stop; it is now `c4_merging_context_merged_then_primary_conflict_is_passed_over` (the Context-stage merge is published, the warning names the path, nothing left) and writes the golden. It needs SSH because it is the end-to-end check over the real transport.

Checks (all in the worktree, `devenv shell`)
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean.
- `--lib repository::remote::sync::` 218 passed; `--lib repository::mutation::` 225 passed.
- SSH tier by path (whole targets, once): mutation_remote 811 cases, comment_publication 41, remote_merge_recovery 29, remote_synchronization 70, remote_observation 15, ssh_transport and remote_polling green; cli_remote 165 cases passed except 2 that asserted the human comment text (`c4_interruption_comment_add_then_item_sync`, `c4_interruption_operation_resume_then_item_sync`); I updated them and reran both by name: pass.
- `--test mutation_contract` 53, `--test read_contract` 75, `--test mutation_replay`, `--test cli discussion:: / comment / resume`, `--bin manyhands-cli human_collaboration`: pass.
- Not run: the rest of the fast tier (not mine); `MANYHANDS_REQUIRE_SANDBOX=0` was set, so sandbox tests skip. No `src/factory/` or factory CLI verbs changed. `git merge-tree --write-tree HEAD main` is clean and main is an ancestor.

Notes for review: the desktop only got a field added to a test-built DTO (it does not display the warning); proposed follow-up: show the warning in the desktop, and decide whether a PR-mode link and the warning should both be given.

— implementer, implementer, Hamilton