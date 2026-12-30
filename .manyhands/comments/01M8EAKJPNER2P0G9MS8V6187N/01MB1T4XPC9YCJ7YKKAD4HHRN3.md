---
id: 01MB1T4XPC9YCJ7YKKAD4HHRN3
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T21:08:54.656141889Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Third round (implementer): review R3 finished; HEAD carries the work.

R3, malformed or missing configuration, through the public boundaries: (1) conflict show (conflict_read.rs) no longer fails with recovery_required when the configuration cannot be read (missing or invalid); it shows the recorded pending conflict with state conflict_pending and next_action abandon, read only (unreadable_configuration_answer). (2) The give-up offer (outcome.rs offering_stranded_conflict) now also decorates an invalid_configuration answer of conflict resolve, operation resume, item sync and repo sync: the message names the configuration and conflict abandon, and conflict.show and conflict.abandon are offered. Other invalid_configuration gates are unchanged. Test: an_unreadable_configuration_strands_the_conflict_and_offers_the_give_up now runs a malformed file and then a missing file through conflict show (abandon, same operation) and the public Mutation::OperationResume (message and ConflictAbandon action); it failed before the change (show answered recovery_required). Changed answer: mutation_remote c4_conflict_read_invalid_configuration pinned show's recovery_required for an unreadable configuration; it now asserts conflict_pending with next_action abandon.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0), this round touching conflict_read.rs, outcome.rs and two tests: fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: clean. test --test e2e: 5 ok. --lib repository::remote:: 543 ok; --lib repository::mutation 237 ok. SSH: mutation_remote c4_conflict_read_ 22 ok and the changed case ok alone after the update (it was the one failure before); cli_remote c4_conflicts_ 10 ok; cli recovery_tables:: 5 ok. Earlier-round runs of the other areas (cli, mutation_contract, read_contract, mutation_replay, remote targets, c5_/c4_ SSH filters) stand: this round's code change is confined to the conflict read's error path and the offer decoration. Real-sandbox tests skip in the worker. No src/factory change.

Proposed follow-up unchanged: the desktop sheet could offer Give up directly on next_action abandon.

— implementer, Hopper