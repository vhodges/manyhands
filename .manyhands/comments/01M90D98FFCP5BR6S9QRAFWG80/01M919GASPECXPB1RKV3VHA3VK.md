---
id: 01M919GASPECXPB1RKV3VHA3VK
item_id: 01M90D98FFCP5BR6S9QRAFWG80
created_at: 2026-12-04T19:46:40.493872179Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
**Review-ready (2026-12-04).** All ten plan tasks are done on this branch; the code is at `75f94380`, and the later commits are the ledger and this status. Published. Ticket and document create and save, and comment add, take an optional `metadata` object in the library and the CLI; `ticket list`, `ready`, `blocked`, `plan` and `document list` take a repeatable `--metadata` filter; human `ticket show` and `document show` print `Metadata:` lines. Execution ledger: `docs/plans/2026-12-04-front-matter-metadata-execution.md` on this branch.

- Task 9 `9f16c9a4`: the canonical-content, CLI-contract and relationships RFCs, and in both skill trees the tickets, documents, comments and finding-work skills and the CLI conventions and errors references, describe the input and the filter.
- Final whole-branch review (Opus) on `4a26537e..c952c607`: ready to merge with fixes, 0 Critical, 0 Important, 4 Minor. One fix wave, `74b9e628` (a stale-token test fixture, three doc comments, and the refusal wording and usage-error rows in the CLI contract, the tickets skill and the errors reference); a scoped re-review found every finding addressed and nothing new. Minors left as triaged are recorded with their rulings in the ledger.
- Owner note during the gates: `priority` is becoming a standard ticket field, so this branch's tests and examples now use `component` (`parser`) instead, and the tickets skill's examples drop `estimate` too, because the implementation-queues PRD lists estimates as a planning field to come (`4949a9b7`). The design's Intent sentence and the plan's two test descriptions were saved to match and published. Uses of `priority`, `labels` and `estimate` as unknown metadata that were already on main (`tests/fixtures/cli_v1/cli_ticket_list.json`, `tests/fixtures/read_v1/…`, `tests/read_items.rs`, the desktop conflict tests) are left for the work that makes them standard.
- Main moved twice more (`4a26537e` research document, `1b026249` implementation-queues PRD, both docs only): merged as `c952c607` and `75f94380`, never rebased; `git merge-tree --write-tree HEAD origin/main` is clean.

Verification, all through Devenv:

- Static gates on `75f94380`: `cargo check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, all exit 0.
- Fast tier (the AGENTS.md list, `--skip repository::local_sync::`, with `--no-fail-fast`) on `74b9e628`: 30 test binaries, 6772 passed, 3 failed, in about 1 h 51 min on a loaded machine. The 3 are the known desktop scheduler flakes in `--bin manyhands`; rerun alone by exact name, all pass. After `4949a9b7` (tests and docs only) the four renamed tests ran by exact name and `cli skills::` ran (8), all passing.
- SSH targets on `75f94380`, one at a time, chosen by the AGENTS.md table for the paths this branch touches (`src/repository/mutation/`, `src/repository/comment_publication*`, the CLI under `src/bin/manyhands-cli/`, `tests/mutation_remote/`): `mutation_remote` 811 SSH cases passed in 51 min 45 s, `comment_publication` 41 passed in 2 min 40 s, `cli_remote` 167 passed in 13 min 5 s.

Named edits to pre-existing tests E-1 to E-7 were made at the approved sites only; the ledger lists each with its commit.

Merge notes: no registry or file-format migration (unknown keys were already kept through every save); the skills' minimum CLI version is raised at the next release, as for every skill change; native CI runs after merge, only on the owner's dispatch. When `priority`, `queue` and `assignee` become standard ticket fields, they must join the ticket's owned keys in `src/canonical/metadata.rs` (`is_owned_key`), so a metadata write can no longer set them.

Waiting for the owner's review. The ticket stays open until the review is approved and the close is previewed.