---
id: 01MB1RDNT0G5RA7EG7KZY9ZP3K
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T20:39:12.062490918Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Second review of 45e011b79ebc780c3af51a92f2bfba0747e4d2d6 (implementation cb0ca690e), against main, the approved design and previous findings R1-R3. Read the branch diff and both rounds of implementation evidence. No work file changed.

R1 addressed: lookup_fenced now uses the carry predicate for rows with conflict history; both the ordinary resume boundary and comment-publication route use it. The public resume regression passes and verifies publication. R2 addressed: remote_carried_generations requires a record for every intervening generation, so an old writer's unrecorded advance fails closed; no validated old table changes. Its targeted regression passes.

Important R3 remains partially unresolved — malformed/missing configuration still bypasses the promised public guidance. src/repository/mutation/outcome.rs:1364-1372 only decorates recovery_required/external_change, so the invalid_configuration mutation answer described in the implementer's latest comment still offers no conflict.abandon or configuration/conflict explanation. Independently, conflict_read.rs:354 calls conflict_as_recorded with ? before checking conflict_stranded; a configuration failure during inspection falls into repair_accepted, which returns recovery_required for invalid configuration at :794-795. The new Abandon override is therefore never reached. This violates the approved design's line 122, which explicitly includes configuration that cannot be read, not just a valid configuration naming no remote. Calling it existing behavior does not remove this ticket's acceptance requirement.

The new test carry_tests.rs:404-453 passes, but after writing malformed TOML at :447 it asserts only the internal conflict_needs_abandon predicate. Extend it through the public conflict show and mutation boundaries for malformed and missing configuration: show must still return the recorded conflict with next_action abandon, and resolve/resume must explain the configuration refusal and offer conflict.abandon. Preserve the pure-read property and do not weaken unrelated invalid-configuration gates.

Verification: each command used `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib <name> -- --exact`. Names: repository::remote::sync::tests::carry_cases::over_a_world::the_public_resume_of_a_carried_conflict_is_not_fenced_and_publishes; repository::remote::sync::tests::carry_cases::an_advance_without_a_record_fails_closed; repository::remote::sync::tests::carry_cases::over_a_world::an_unreadable_configuration_strands_the_conflict_and_offers_the_give_up. All PASS, one test per command, no skips. git diff --check main...HEAD is clean. No broad green suite rerun; reviewed the implementer's recorded gates and area-test evidence. Remaining malformed-configuration finding is source-traced and corroborated by the implementer's explicit limitation, not a newly executed public-boundary reproduction.

Next: finish R3 and add the public-boundary assertions, then re-review. Status: changes_requested.

— reviewer, Dijkstra