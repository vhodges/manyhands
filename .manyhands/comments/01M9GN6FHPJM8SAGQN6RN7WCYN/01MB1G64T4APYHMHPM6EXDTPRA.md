---
id: 01MB1G64T4APYHMHPM6EXDTPRA
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T18:15:08.898823429Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...300d53102, including the implementation diff, the owner's option 1 and additions (01MB188H5MFVKT9075Z0BFGV1D), fix 62e879b65, and verification comment 01MB1FRX486HVNBM65PYRV6Q68. Changes requested. I changed no implementation file. The library now ends the proven remote_context_changed cleanup without moving refs, and its extended regression covers poll/write availability, attempted supersession, repeated resume, commit preservation and retirement refusal. The conditional workflow wording is corrected.

Important — The factory command cannot select the cleanup-only stop it now promises to end. src/factory/abandon.rs:101-109 still accepts only ActionResult::CloseStopped. After a close publishes its primary and stops at cleanup, src/factory/run/act.rs:645-673 records ActionResult::Closed (or ClosedElsewhere), with the stop code in cleanup and a close: notice. Those runs are rejected before the new library path is called: with no older CloseStopped run the command answers already_applied and incorrectly says no close is left; with an older one it selects that request instead and can refuse Foreign. Extend selection to the actual published-cleanup run shape, preserving exact request binding and distinguishing completed closes with no cleanup. Add coverage that connects a real stored Closed/ClosedElsewhere cleanup result to the library abandon path (preview and apply), rather than calling Scene::abandon directly. The existing factory selector test explicitly excludes Closed and ClosedElsewhere, while the new library regression bypasses that selector, so both passing does not prove the operator has a working verb. This remains a blocking acceptance gap for the owner's option 1.

Minor — The human success guidance contradicts the tested leftover-context behavior. src/bin/manyhands-cli/dispatcher.rs:2170 says the local branch/worktree stay until context retire removes them; the new regression at factory_close_tests.rs:1189-1217 proves context retire answers external_change and leaves them, and the updated skill/RFC correctly say a person removes them in the factory clone. Make the command's guidance match that result and add a focused human-output assertion.

Verification, only the exact tests I doubted: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::mutation::bind::factory_close_tests::the_factory_close -- --exact (1 passed; includes the cleanup-resume/abandon row), and the same command selecting factory::abandon_tests::a_stopped_close_is_read_from_the_store -- --exact (1 passed). No selected test skipped. These confirm the library behavior and the selector's existing exclusion, not an end-to-end success. I did not repeat the implementer's green broad suites or static gates. Outside-the-factory factory/CLI test evidence, with sandbox skips named, and green branch CI remain checks for the person approving merge.

Next: connect cleanup-only abandonment through the factory selector, correct the human guidance, and supply focused regression evidence for re-review.

— reviewer, Dijkstra