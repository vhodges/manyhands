---
id: 01M9A3R2E9MGNMTQJNFEM7NV47
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-08T05:59:13.158579491Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint for Tasks 4 to 7, 2026-12-07. Ledger at `026a981b` on this branch. Implementer Sonnet 5.5, reviews and the design checkpoint Opus. Every table ran red against stubs before its code; static gates clean at each task's commit (the implementers' runs).

Task 4, skipping, pausing and choosing (`017458f3..58ec749a`): `pause.rs`, `choose.rs`, `StoreChoiceState`, `paths::is_definition_hidden`. Review: 1 Important (a held ticket was taken while flagged, parked or stuck), fixed with rulings 4-3 (incomplete governance pauses even an ungoverned repository), 4-4 (a hub whose clone is skipped pauses its repositories as `unreadable`) and 4-5 (pause-reason order).

Task 5, the lock and notices (`851304b1..1099af62`): `lock.rs` (no `unsafe`; checked by device and inode) and `notice.rs`. Review: 1 Important (two tests waited in real time), fixed in two rounds; ruling 5-1 (the lock file exactly 0444 whatever the umask) and 5-2 (a real-time failsafe instead of a call cap; a self-re-running test asserted to run one test).

Task 6, `factory setup` (`a14f099f..35ef5055`): `setup.rs` with `ServiceSteps` (ruling 6-1) and `running` (ruling P-1). Review: 1 Important (three tests would fail off Unix), fixed with rulings 6-3 (a `commondir` refused) and 6-4 (a replaced pin refused).

Task 7, the dispatcher's loop and status (`ee5b9c77..7aa32c26`), test-first with a design checkpoint: ten tables, including the owner's decision 16 (a poll killed mid-way is resent at the next start, through a `pending_polls` table); the checkpoint changed 23 rows, added 21 and settled sixteen questions (rulings 7-2 to 7-7). Review: 1 Important (the survey used the definitions from before the tick's polls), fixed with rulings 7-8 (a store read failure while waiting stops the dispatcher) and 7-9 (the passphrase gate closes only after a tick that polled).

Minor findings from every task are deferred to the final review (listed in the ledger). Next: Task 8, the two result codes.