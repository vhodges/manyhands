---
id: 01M9TMHNFYFT2DSTNJYMVV2365
item_id: 01M8M2Y06QV19AY13M601VD8B9
created_at: 2026-12-14T16:00:37.633768478Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA 40de062a. Owner decisions in the ticket: a withdrawn ticket's kept link counts as outstanding; the desktop is out of scope.

Plan:
1. Library: factor the body of `show_item` into a session-level `show_item_in` and add `outstanding_pull_requests` (read/items.rs): for each `pull_request_links` row, read the item as `show_item` does and keep it when `pull_request` is set, so the rule is `show_item`'s by construction. A row whose item the index does not hold is skipped; any other failure gives an empty list and the new problem `pull_requests_unreadable`, as `operations_unreadable` does.
2. DTO: `RepositoryInspectionDto.pull_requests: [{id, kind, slug, pull_request}]`, ordered by kind then ID; empty for an unregistered root.
3. CLI: human `repo inspect` prints one `Pull request: <kind> <id> <slug> <link>` line per entry. Schema `repository_inspection.schema.json` plus `pull_requests_unreadable` in the problem schemas and `results.rs`.
4. Skills (manyhands-finding-work, manyhands-repositories, recovery mention) and dated amendments to the RFC, Cycle 04's decision 12 and K-10.

Acceptance evidence:
- table-driven outstanding-rule test (closing, withdrawn, closed ticket; document promoted by pull request, one the primary holds, one edited again after its merge): `tests/read_items.rs` (reuses its fixtures), by exact name;
- `repo inspect` contract: `tests/read_repository.rs`, plus the existing `repo_inspect_matches_its_schema_and_golden` golden updated for the empty field;
- one golden with the field populated: `tests/read_contract.rs`;
- human rendering: `src/bin/manyhands-cli/human_tests.rs`.
No SSH case: nothing depends on the transport.

— implementer, implementer, Hamilton
