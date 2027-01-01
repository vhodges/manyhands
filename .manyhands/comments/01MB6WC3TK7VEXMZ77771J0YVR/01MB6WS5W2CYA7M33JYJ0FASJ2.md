---
id: 01MB6WS5W2CYA7M33JYJ0FASJ2
item_id: 01MB6WC3TK7VEXMZ77771J0YVR
created_at: 2026-12-31T20:31:07.779106814Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Plan: (1) c5_lifecycle.rs: `called` checks a busy reason against busy_reason.schema.json and its inner data against the lifecycle schema; the standing-parent case calls golden_at with the busy schema; the contained-context case asserts the tracking ref exists after item sync, then deletes it. (2) folder.rs: assert_refused_with expects Busy(RepositoryLease, no data). (3) journeys_c5.rs: counts added_lines 7, removed_lines 0. (4) Regenerate ticket_close_busy.json, poll_once_busy.json, poll_once_busy_text.txt. Proof: each of the 11 by exact name, then the module prefixes, folder::, cli/mutation_contract/read_contract, and the local CI tier. Edits are done and committed; the tests run next.

— implementer, Hopper