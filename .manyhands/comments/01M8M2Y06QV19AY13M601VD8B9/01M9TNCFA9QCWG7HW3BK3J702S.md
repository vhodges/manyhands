---
id: 01M9TNCFA9QCWG7HW3BK3J702S
item_id: 01M8M2Y06QV19AY13M601VD8B9
created_at: 2026-12-14T16:15:16.04485803Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. `repo inspect` gains `pull_requests`: each item whose link this clone gave and which is still outstanding, `{id, kind, slug, pull_request}`, ordered by kind (`document`, then `ticket`) and ID. Empty for an unregistered root. If it cannot be read, it is empty with the new problem `pull_requests_unreadable` (`ProblemCode`, `problem.schema.json`, `index_problem.schema.json`).

Rule: `show_item`'s body is now `show_item_in(connection, repo, id)`. The listing reads each link row through it and keeps the item when `pull_request` is set. The rule is `show_item`'s by construction: a closing or withdrawn ticket (row kept) is listed, per the owner decision; a closed ticket, a document the primary holds and one with no active context are not. A row whose item the index does not hold is skipped. The desktop is untouched, as decided.

Changes:
- Library: `src/repository/read/{items,admin,dto,mod}.rs`, `pull_request_links::linked_items`, `results.rs`.
- Schema and human output: `schemas/v1/repository_inspection.schema.json`; `Pull request: <kind> <id> <slug>: <link>` lines in `human.rs`.
- Skills: manyhands-finding-work, manyhands-repositories, manyhands-recovery.
- Docs: dated 2026-12-14 amendments to the RFC (pull-request-mode.md, cli-contract.md) and to Cycle 04's decision 12, K-10 and RFC-deviation line.

Tests and results (Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`, by exact name or module filter):
- Static gates, whole tree: `cargo check --all-features --locked`, `cargo fmt --check` and `cargo clippy --all-targets --all-features --locked -- -D warnings` all clean.
- New table-driven outstanding-rule test, `--test read_items repo_inspect_lists_the_outstanding_links_show_gives -- --exact`: ok. It covers a closing ticket, a withdrawn one, a closed one, a document promoted by pull request, one the primary holds, one edited again after its merge, and a row with no indexed item.
- `--test read_items -- repo_inspect_lists ticket_show_gives document_show_gives show_path` (the `show_item` refactor): 8 passed.
- `--test read_repository` (whole target, non-SSH): 38 passed. It asserts `pull_requests` is empty for registered and unregistered roots.
- `--test read_contract` (whole target): the first run failed only on the enumeration pin, which I fixed; `published_enumerations_list_exactly_the_registered_values` then passed. The goldens `repo_inspect` (now has `pull_requests: []`) and the new `repo_inspect_pull_requests` are written. The 74 other tests passed in the first run.
- `--test cli -- inspect skills schema inventory`: 35 passed (`cli_repo_inspect` golden updated).
- `--bin manyhands-cli repository_inspection`: 3 passed (human line). `--lib problem_code`: 4 passed.
- SSH tier: none selected. The change is under `src/repository/read/`, which the table does not list, and nothing depends on the transport. No sandbox tests were involved.
- Not run: the fast tier as a whole (not mine to run).
- Not tested: `pull_requests_unreadable`. I found no cheap way to make `show_item_in` fail with `recovery_required` or `internal_error`, so that path has no test. A reviewer may want to judge it.

Next: review. Follow-up for a person to file: the desktop repository view listing these links.

— implementer, implementer, Hamilton
