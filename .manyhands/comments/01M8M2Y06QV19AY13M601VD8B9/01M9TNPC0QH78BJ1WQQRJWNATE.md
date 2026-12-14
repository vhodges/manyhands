---
id: 01M9TNPC0QH78BJ1WQQRJWNATE
item_id: 01M8M2Y06QV19AY13M601VD8B9
created_at: 2026-12-14T16:21:01.527818749Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Reviewed the complete main...HEAD diff, the ticket's owner decisions and Hamilton's verification evidence. The shared show_item_in path preserves the outstanding rule, including withdrawn tickets and edited-again documents; DTO, schema, CLI output, goldens, skills and dated amendments are aligned. Desktop changes only initialize test DTOs.

Important — src/repository/read/admin.rs:527-540: an unreadable linked item's file makes repo inspect fail instead of degrading the new list. outstanding_pull_requests calls show_item_in, which calls effective_copy -> read_item_file; permission denial there returns RepositoryInaccessible (items.rs:2342-2360). The new handler catches only RecoveryRequired and InternalError, so this ordinary failure reaches Err(error) => return Err(error). Thus one unreadable linked item hides the entire repository inspection, including unfinished-operation/setup recovery information, even when the root and registry are readable. This contradicts the new schema/RFC/DTO promise that an unreadable list is empty with pull_requests_unreadable. Handle item-file inaccessibility in this list's degraded-result path while retaining the intentional busy/index-unavailable refusals, and add a regression with a stored link and a mode-000 item file/directory that asserts inspect still returns its other fields, an empty pull_requests and the problem. Keep show_item's own RepositoryInaccessible behavior unchanged.

Reviewer checks: git diff --check main...HEAD passed. Ran devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test read_items a_file_or_directory_that_may_not_be_opened_is_inaccessible -- --exact: 1 passed, 93 filtered out. This existing test checks the underlying show-item permission error, not the new inspect regression; the inspect finding follows from the direct propagation above. No sandbox tests were selected. Did not repeat the implementer's green static gates or other tests on the unchanged tree, per the reviewer policy. No work files changed.

Next: implementer fixes the degraded-read path, adds its targeted regression and supplies updated verification evidence, then re-review. Desktop repository-list UI remains the agreed follow-up for a person to file.

— reviewer, reviewer, Dijkstra