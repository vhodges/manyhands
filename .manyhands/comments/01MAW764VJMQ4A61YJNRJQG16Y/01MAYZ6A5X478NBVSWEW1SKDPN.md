---
id: 01MAYZ6A5X478NBVSWEW1SKDPN
item_id: 01MAW764VJMQ4A61YJNRJQG16Y
created_at: 2026-12-28T18:39:19.991586308Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready (implementer). Branch head 035100e50, main merges clean (`git merge-tree --write-tree HEAD main`).

What changed
- `src/results.rs`: reasons `not_a_folder` and `no_worktree` with the ticket's guidance verbatim. Checked against `context materialize` (cli-contract line 217: it makes `.manyhands/worktrees/<ID>` for the existing local branch, refuses other cases) and Git; the wording stands.
- `src/repository/discovery.rs`: the listing now lists any ULID-named entry under the worktree base (a link or file is read first as `not_a_folder`) and, when the base was listed whole, each local `manyhands/ticket|document/<ULID>` branch no entry is named for (read as `no_worktree`; kind from the branch as for the other reasons).
- `src/repository/basis.rs`: an item context's basis records the type of its worktree entry (new `entry` field, decodes with a default), so a link replaced by a folder is seen.
- `src/repository/read/invalid_contexts.rs`: a context release that removed the worktree and has not deleted the branch (`operation_records`, action `release_context`, not completed) holds the item as `operation_pending`. This is a state Manyhands does leave (release.rs step 6 can keep its row pending after step 5), which the ticket asked me to look for.
- Docs: index RFC amendment, cli-contract reason list, `skills/manyhands-recovery` (installed copy refreshed).

Decision on "which basis": not the primary's. The branches are listed on every refresh and read that lists contexts, so a created branch is a context with no stored row (observed), and a deleted one is no longer listed (rows deleted). I first put them in the primary's basis and it made every new context re-observe the primary (whole_refresh_tests caught it), so I dropped that.

Cost, measured (debug build, 2000 loose `manyhands/ticket/*` branches): the glob listing 6 ms, the whole context listing 20 ms before I replaced a quadratic dedupe with a set. One extra listing per refresh and per read that lists contexts; negligible beside a refresh.

Changed answers (fixtures that stand for a cleaned-up context now delete the branch too, since a branch left with no worktree now reads as needing repair): `whole_refresh_tests::a_refresh_reconciles_a_removed_worktree` (plus a new `a_refresh_observes_a_removed_worktree_whose_branch_remains_once`), `tests/discovery_rebuild.rs refresh_removes_rows_for_a_stably_disappeared_active_worktree`, `tests/support/presentation.rs removed_outside`, `tests/read_relationships.rs two_merged_branches_form_a_cycle...`, and `discovery::tests::an_invalid_worktree_is_observed_as_its_own_invalid_context` (expects the other item's branch as a context with no worktree).

New tests: discovery table rows for a file entry and a branch with no worktree; listing test for branches made/deleted (and that the primary's basis ignores them); entry-type basis test; base-missing/unlistable test; read table rows (`REASONS`, ticket and document, branch-only) in `tests/read_items/invalid_context.rs`; ticket and document on the primary for both reasons; the release hold. No SSH case.

Checks (all through devenv, `MANYHANDS_REQUIRE_SANDBOX=0`; sandbox tests skip here)
- Gates: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: all pass. `cargo test --locked --test e2e`: pass.
- `--lib` for `results::`, `skills::`, `factory::workflow_tests`, `factory::agent_tests`, `repository::tests`, `repository::read`, `repository::discovery`, `repository::basis`: pass. Before that, one whole `--lib -- repository:: results` run found 8 failures: 6 in `whole_refresh_tests`, `command_index_tests::each_command_indexes_only_its_contexts` and `read::graph::tests::a_relationship_check_reads_a_moved_context_from_disk` all came from the primary-basis choice and passed after dropping it; the closure tests that failed in an earlier overloaded run pass alone. I did not rerun that whole `--lib` run after the final change; I reran `whole_refresh_tests::`, the two others and `repository::discovery::`/`basis::` (all pass).
- Targets, each whole: `discovery_rebuild`, `local_authoring`, `mutation_relationships`, `repository_enablement`, `read_boundary`, `read_comments`, `read_contract`, `read_credentials`, `read_items`, `read_relationships`, `read_repository`, `read_status`, `mutation_contract`, `canonical_foundation`: pass (the failures in `discovery_rebuild`, `read_comments`, `read_relationships` above were fixed and those three plus `read_items` and `read_status` rerun green). `--test cli -- skills:: inventory:: exits:: recovery_tables::`: pass.
- Not run: desktop tests (no desktop change; "Needs repair" already keys on context kind `invalid`), SSH targets, the regression suite.

Open points for a person
- A stale Git registration at the worktree path (folder deleted by hand, `.git/worktrees/<ID>` left) reads as `no_worktree`; I did not verify that `context materialize` succeeds over it, and `git worktree prune` may be needed first. The ticket's guidance is kept as written.
- A branch kept after a merge on the forge with its worktree removed now reads as needing repair; `context cleanup` / `context retire` is the real fix there, not materialize. Guidance for that case is a possible follow-up.

— implementer, Hamilton
