---
id: 01MB1H3QV127EWBG0J7MF1JT2H
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T18:30:58.941684368Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready (implementer). Branch HEAD carries the work; all on commits of this branch.

What changed
- New table remote_forgetting_fences (state.rs): the generation of each repository's last fence that did not carry evidence (a change of remote name, primary branch or endpoint digest). Migration seeds it at the current generation, so a conflict pending when this ships can be given up but not carried. No existing table changed.
- reservation.rs: reacquire (conflict resolve), restart (resume/continuation) and owned_record accept a row of an older generation when it has conflict history and its generation is at or after the last forgetting fence (current_or_carried); the observation batch of a carried continuation is committed under the current generation.
- Refusal: conflict resolve, operation resume, item sync and repo sync answer recovery_required/external_change with a message naming the configuration change and offer conflict.show and conflict.abandon (mutation/outcome.rs). conflict show reports next_action `abandon` (new enum value; schemas/v1/conflict.schema.json, desktop waits_remote updated). Registration neither refuses nor warns (owner decision).
- Docs: cli-contract (conflict show/resolve row, promote/close row), git-workflow RFC amendment, skills (sharing-and-sync, recovery; installed copies refreshed).

Tests (new): src/repository/remote/carry_tests.rs: table over key change, unreadable plan (carried: resolve finishes) and URL, remote-name, primary-branch change (refused); a real conflict over the publication world: key change then resolve, resume and publish; remote-name change then refused resume with the abandon offer, show says abandon, give-up succeeds; migration of a registry without the table. Changed answer: tests/cli_remote/lifecycle.rs c5_lifecycle_walk_retained_conflict_under_key_select_close now finishes the close (it pinned the stranding); comments in c5_cancel.rs updated (their assertions hold: a resend meets the conflict again as before).

Checks run (devenv, MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, desktop release clippy: clean. test --test e2e (no all-features): ok. --lib repository::remote:: 540 ok; --lib repository::mutation ok; --lib skills:: ok; --lib factory::workflow_tests and factory::agent_tests ok; --bin manyhands desktop::services: 328 ok, 8 submissions tests timed out at 10 s under load and passed on rerun alone (11 ok); targets mutation_contract, read_contract, mutation_replay, remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery, cli (562, whole, covers skills::, inventory::, exits::, recovery_tables::) ok; mutation_confirmation: 192 ok and 1 failed under load (abandon::a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy), passes alone. SSH cases (all pass): mutation_remote c5_poll_, c4_merging_, c4_republish_, c4_resume_, c5_lifecycle_tracking_, c4_conflict_read_, c4_resolution_, c5_cancel_, a_resume_; cli_remote c5_polling_, c4_conflicts_, interruption, c5_lifecycle_walk_. Real-sandbox (sandbox_or_skip) tests skip in the worker; none named separately. Not run: mutation_remote c-filters for src/repository/local_sync, closure, promotion, keys, transport (untouched); the CLI/factory outside-the-factory rule does not apply (no src/factory change).

Notes / limits for the reviewer
- A conflict row of an older generation is accepted only when it has conflict history; a fence by an older build that forgets without recording it is still caught for name/branch (the target comparison) but not for a URL-only change.
- Not done: a `conflict show` model change in the desktop (an `abandon` conflict still offers its resolve sheet; its refusal now names the way out). Proposed follow-up: the desktop sheet could offer Give up directly on next_action abandon.

— implementer, Hopper