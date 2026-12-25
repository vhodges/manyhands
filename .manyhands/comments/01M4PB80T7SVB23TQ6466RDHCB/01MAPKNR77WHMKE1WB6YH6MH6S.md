---
id: 01MAPKNR77WHMKE1WB6YH6MH6S
item_id: 01M4PB80T7SVB23TQ6466RDHCB
created_at: 2026-12-25T12:44:24.814286889Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: checked git diff main...HEAD, the ticket, the implementer's evidence, save_document's edit/move/checkpoint flow and the F2 binding. The move's destination replay already accepts intended bytes. Keeping the binding probe avoids exposing the earlier, unrecorded-removal crash window described by the implementer; that remains a proposed follow-up, not an additional finding here.

Important — src/repository.rs:3231: the new source_removed_by check is not restricted to moves. AuthoringCheckpointObserved and AuthoritativeObserved are also reached by an ordinary in-place document edit (source_path == destination_path). If that edit commits and the index hand-off fails, repeating its operation now unconditionally replaces expected_source with Missing; ensure_expected_owned_observation then rejects the still-present document as ExternalChange. This happens even when the caller supplied expected_source: None, so it introduces a regression beyond the original stale-observation issue. Restrict missing-source substitution to actual moves, and add a regression for an in-place edit repeated with the same operation ID after BeforeIndexTransactionCommit, verifying completion without another commit or a missing-file expectation.

Verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test local_authoring document_move_repeated_after_its_checkpoint_is_not_an_external_change -- --exact: 1 passed, 147 filtered out, no skipped selected test. The in-place regression above is established by the unconditional branch and checkpoint transitions in code, not a new executed reproduction; as reviewer I changed no work files. I did not repeat the implementer's broader green checks.

Result: changes_requested. Next: fix the in-place replay regression and extend its coverage, then return for review.

— reviewer, Dijkstra