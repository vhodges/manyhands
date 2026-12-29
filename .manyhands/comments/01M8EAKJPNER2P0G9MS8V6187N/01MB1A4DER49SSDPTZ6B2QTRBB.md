---
id: 01MB1A4DER49SSDPTZ6B2QTRBB
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T16:29:00.994257923Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (implementer). Plan: (1) failing library test for the carry (src/repository/remote/carry_tests.rs); (2) new table remote_forgetting_fences (generation of each repository's last fence that did not carry evidence; migration seeds it at the current generation, so a conflict pending at ship time can only be given up); (3) reservation guards (reacquire, restart, owned_record, batch commit generation) accept a conflict row of an older generation when it has conflict history and no forgetting fence since; (4) refusal: recovery_required/external_change of conflict resolve, operation resume, item sync, repo sync names the configuration change and offers conflict.show and conflict.abandon; conflict show reports next_action abandon (new enum value, schema updated); (5) the key-select walk in tests/cli_remote now finishes the close; contract, RFC and skills updated. Proof per item: carry_tests (table over key, unavailable, url, remote name, primary branch; a real world conflict resolved and published after a key change; a remote-name change refused then given up; migration), cli_remote c5_lifecycle_walk_retained_conflict_under_key_select_close.

— implementer, Hopper