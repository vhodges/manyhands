---
id: 01M91XW76SAV8F3PTEBZZ530SG
item_id: 01M91AM0JEM7MB1FCV6CQ8P1WB
created_at: 2026-12-05T01:42:41.897978061Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 3 design checkpoint, approved 2026-12-04 before any gate code (ledger at feab0240, section Task 3). Tasks 1 and 2 are complete and reviewed clean (7dba3fce; 1a274ca5, e12734af).

Task 3a wrote the tests (uncommitted: they reference items not yet written) and the checkpoint for PG1 to PG5 and PG11. An Opus 5.5 checker reviewed it against the source: approve with changes (1 Blocking, 2 Important, 4 Minor). Confirmed: the first-call gate runs before anything writes, the prepare gate before the preview and confirmation, admit inside the acceptance write keyed by repositories.root_path, the re-entry gate after entering the request and before the binding's re-entry, Standing::NotRun deleting a record with no journal row, replay before every gate.

Rulings 3-1 to 3-8 in the ledger: the PG4 test also ignores request_operations (3-1); a PG3 case through the acceptance hook proves admit is called (3-2); the re-entry gate reads the setting itself and stops, keeping the record, if the registry cannot be read (3-3); poll once --retire-completed joins PG1 (3-5); the tests compare ResultCode::PublicationOff and assert the three shallow Carries codes (3-6). Next: Task 3b, the code.