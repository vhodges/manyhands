---
id: 01M99KTGK0B51T242AAGWDV5Y2
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-08T01:20:56.179061626Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 0 checkpoint, 2026-12-07. `origin/main` `42fd4ff0` was already merged (a no-op merge); status saved `in_progress`. Execution ledger committed at `06fb1cee` and pushed: docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-execution.md.

Ran: `devenv shell -- cargo check --all-features --locked`, clean in 58 s. No test yet.

The citation re-check (a read-only agent) found no wrong path, name, signature or visibility; thirteen corrections (C-1 to C-13) record line drift, a production `match` on `ResultCode` in `src/repository/mutation/outcome.rs` that Task 8 must extend, the named edits as grep found them (E-9 and E-12 unused, E-10 needs no edit, E-11 is `CLI_TEXT_CASES` and the fixture list), and U-1's answer.

U-1: a poll killed in the middle leaves its remote row active, and every later poll with a new request ID answers `busy`, not `recovery_required`, until the same request ID is sent again or a person abandons the row. Ruling T0-2, put to the owner: the dispatcher records each poll's request ID and, at its start, sends a recorded one again, which takes the row over. It lands in Task 7.

Pre-flight scan: rulings P-1 (`running` lands in Task 6, in `records.rs`) and P-2 (the binary's tests of a set-up factory's status are proved in the library instead). Ruling T0-1: the API audit's C5 table is not changed for the two codes.