---
id: 01MB1TK1WW3YF3XY9JSDN3772K
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T21:16:55.875312408Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Third review of 4ddcdcd8e3d95006f22d222eaccdd33e28e44265 (latest implementation e24548a54), against main, the approved carry design and the previous R1-R3 findings. Read the branch diff, ticket, comments and implementer's verification evidence. No work file changed.

Blocking/Important: none remaining. R1 and R2 remain addressed: the public resume/comment fence uses the conflict carry predicate, and every intervening generation needs a carried-generation record, failing closed for an old writer's unrecorded advance without changing validated old tables. R3 is now addressed for a recorded pending conflict: conflict show falls back to registry evidence with next_action abandon when configuration is malformed or missing; the mutation outcome decoration includes invalid_configuration and offers conflict.show/conflict.abandon. The fallback is read-only and unrelated mutation gates stay intact.

Minor documentation note: docs/RFC/cli-contract.md's conflict row, the RFC amendment and skills/manyhands-sharing-and-sync/SKILL.md describe the refusal as recovery_required, but the implementation deliberately preserves invalid_configuration (and sometimes external_change) while adding guidance. State the actual possible codes when next maintaining these descriptions; this does not block the working recovery route.

Verification, each through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo test --all-features --locked --lib repository::remote::sync::tests::carry_cases::over_a_world::an_unreadable_configuration_strands_the_conflict_and_offers_the_give_up -- --exact: PASS, 1 test (valid configuration with no remote, malformed file, then missing file; public resume offers abandon). cargo test --all-features --locked --test mutation_remote c4_conflict_read_invalid_configuration -- --exact: PASS, 1 SSH case (recorded conflict shown under invalid configuration, normal read restored afterwards). Neither selected run skipped a test. git diff --check main...HEAD: clean. Reviewed the implementer's recorded local gates and area-test evidence rather than rerunning green broad suites.

Next: review_passed. The person setting merge_approved must check the branch CI run; the closer performs its prescribed checks. The proposed desktop improvement remains non-blocking.

— reviewer, Dijkstra