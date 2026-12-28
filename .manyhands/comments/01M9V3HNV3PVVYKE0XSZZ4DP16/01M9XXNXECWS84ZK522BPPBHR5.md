---
id: 01M9XXNXECWS84ZK522BPPBHR5
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T22:38:05.525726725Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review fixes done, review-ready again (commit ed42b83c). Both of Dijkstra's Important findings are addressed, and I also fixed the `cli` inventory failure the owner reported in comment 01M9XQ5YGJ74MRHVAF5B6M0JZK.

How each note is addressed
- Pull request link (`bind/sync.rs`): the warning no longer replaces the link. `PrimaryMergeConflictDto` gains a required nullable `pull_request` member, which holds the link the answer would have given. The same member is in `comment_mutation.schema.json`, and `primary_merge_conflict.schema.json`, `cli-contract.md` and the Git-workflow RFC are amended. The fold is the helper `warn_of_primary_merge`. Test: `--lib repository::mutation::bind::sync::tests::the_primary_merge_warning_keeps_the_pull_request_link` (a PR-mode closing ticket keeps its link, a direct one gets null, and the stored form reads back).
- Interrupted push (`remote/sync.rs`): new `recorded_primary_skip` reads the warning back from the recorded Primary step (applied with no change, incoming commit not in the head), then recomputes the conflicted paths from those frozen oids. It is called in both early-finish paths (`PushVerified`, and `PublicationIntent::Verified`) when the setting is on. It creates no conflict and holds no reservation. Test: `--lib …publishing_past_a_primary_conflict::the_skipped_merge_is_read_back_from_the_recorded_steps` (conflict gives the paths, a clean merge gives none). I did not add an injected-interruption integration case: the unit test pins the read-back, and an SSH case is not justified under the testing rules. A completed same-request replay already reads the stored data, which now holds the member.
- Owner's failure (1): `primary_merge_conflict` is registered for `item sync` in `tests/cli/inventory.rs`, and the golden `item_sync_primary_merge_conflict` gains `"pull_request": null`. Failure (2), the `read_contract` enum pin, is not this ticket's.
- Boxed `PullRequestDto` in the warning, since clippy flagged `Seen` growing.

Checks (all in the worktree, `MANYHANDS_REQUIRE_SANDBOX=0`)
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean.
- `--lib` the 5 tests of the `publishing_past_a_primary_conflict`, `the_primary_merge_warning…` and `a_branch_that_conflicts_with_the_primary…` filters: 5 passed.
- `--test cli -- inventory`: 8 passed. `--test mutation_contract`: 53 passed.
- SSH tier by path (`src/repository/remote/`, run once, whole targets): `remote_synchronization`, `remote_merge_recovery`, `remote_observation`, `comment_publication`, `ssh_transport`, `remote_polling`, `cli_remote` and `mutation_remote` (811 cases) all exit 0. The one case that needed a change, `c4_merging_context_merged_then_primary_conflict_is_passed_over`, now expects `pull_request: null`.
- Not run: the rest of the fast tier (not mine); sandbox tests skip under `MANYHANDS_REQUIRE_SANDBOX=0`. No `src/factory/` or factory CLI verbs changed. `git merge-tree --write-tree HEAD main` is clean and main is an ancestor.

Proposed follow-up (not done): show the warning in the desktop.

— implementer, Hopper
