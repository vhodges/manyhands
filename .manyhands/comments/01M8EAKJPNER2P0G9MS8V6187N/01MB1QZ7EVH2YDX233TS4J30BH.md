---
id: 01MB1QZ7EVH2YDX233TS4J30BH
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T20:30:51.039110891Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Second round (implementer): review R1-R3 addressed; HEAD carries the work.

R1 (operation resume boundary): state::lookup_fenced, which the resume boundary and the comment route use, no longer fences a row that held a conflict and is carried (same predicate as the reservation guards); every other row keeps the plain generation fence. Test: the_public_resume_of_a_carried_conflict_is_not_fenced_and_publishes (key change, resolve, public Mutation::OperationResume answers ok and the bare tip equals the clone's). The comment route shares the same function and has no separate case.

R2 (mixed versions): remote_forgetting_fences is replaced by remote_carried_generations (new table; no table an older build validates changes). This build records each generation it advances with the evidence carried; a conflict row is accepted only if every generation after its own is recorded. A forgetting fence, a generation an older build advanced (it ignores the table) and every fence before the table existed leave a gap and fail closed. Tests: an_advance_without_a_record_fails_closed (a raw generation advance after a key change is refused), a_registry_made_before_the_record_carries_nothing (migration leaves it empty), and the existing table over key/unavailable/url/name/branch. Docs (RFC amendment, cli-contract row) say so.

R3 (unreadable configuration): conflict show's next_action abandon and the refusal's abandon offer now also hold when the configuration read now gives no publication remote to resolve against (give_up.rs conflict_stranded; read only). Test an_unreadable_configuration_strands_the_conflict_and_offers_the_give_up: a configuration naming no publication remote shows abandon, resolve is refused and the public resume offers conflict.abandon; for a file that cannot be parsed, conflict_needs_abandon is true, but the repository answers invalid_configuration (with repo.inspect) to its mutations before this offer, and conflict show itself reads recovery_required; that is existing behavior and I left it.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: clean. test --test e2e: 5 ok. --lib repository::remote:: 543 ok; --lib repository::mutation 237 ok; --lib repository::comment_publication 46 ok; --lib skills:: 4, factory::workflow_tests 4, factory::agent_tests 5 ok; targets mutation_contract 54, read_contract 76, mutation_replay 433, remote_reservation 13, cli 562 ok; remote_polling, remote_observation, remote_synchronization, remote_merge_recovery ran with no failure line (their summary line was not captured by my filter, so I cannot quote counts). SSH cases all passed: mutation_remote c5_poll_ 90, c4_merging_ 26, c4_republish_ 26, c4_resume_ 17, c5_lifecycle_tracking_ 14, c4_conflict_read_ 23, c4_resolution_ 41, c5_cancel_ 99, a_resume_ 18; cli_remote c5_polling_ 23, c4_conflicts_ 10, interruption 46, c5_lifecycle_walk_ 9. Real-sandbox tests skip in the worker. Desktop untouched this round. No src/factory change.

Proposed follow-up unchanged: the desktop sheet could offer Give up directly on next_action abandon.

— implementer, Hopper