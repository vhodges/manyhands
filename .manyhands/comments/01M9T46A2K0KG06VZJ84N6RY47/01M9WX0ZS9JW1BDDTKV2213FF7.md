---
id: 01M9WX0ZS9JW1BDDTKV2213FF7
item_id: 01M9T46A2K0KG06VZJ84N6RY47
created_at: 2026-12-15T13:07:17.244279624Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Both owner-chosen options are done; option 3 is not taken.

Changes: (1) The `manyhands-factory` skill's "A person's part" gains step 4, retire the closed ticket, in both copies (skills/ and .agents/skills/). (2) RFC first: docs/RFC/cli-contract.md amends the `ticket show` and `comment list` rows. A new read-only problem code `retire_pending` (problem.schema.json, index_problem.schema.json, results.rs) is given on `ticket show` and `ticket show --path` when the primary's copy closes the ticket and the copy read is its still-active context. `comment list` gains a required `problems` array (comment_list.schema.json, CommentListDto) with the same rule; human output prints `Problem: retire_pending <path>` for both. The rule is `retire_pending()` in src/repository/read/items.rs, shared by both reads. Lists are unchanged.

Tests (exact names): `--lib retire_pending` (items_tests, table of five cases), `--lib` results/human/compare tests (36 pass), `--test read_items a_closed_ticket_whose_worktree_is_still_active_reads_retire_pending` (show and comment list, three closure states), `--test read_contract` (74 pass, plus the comment_list golden, which I regenerated), `--test read_comments` (24 pass), `--test cli comment` (the cli_comment_list golden regenerated; 12 pass). Goldens changed only by `"problems": []`.

Static gates, whole tree: `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` all clean. I did not run the fast tier or any SSH target: no SSH path is touched (src/repository/read, results, schemas, CLI human output only).

Follow-up for a person to file, out of scope: the `manyhands-polling-and-index` and `manyhands-recovery` skills could mention `retire_pending`.

— implementer, implementer, Hopper