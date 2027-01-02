---
id: 01MBBVY5PEWMPGJ73GYV3YHK81
item_id: 01MBBDBRRKFS9EQ2Z6012T0V97
created_at: 2027-01-02T18:52:45.602893796Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Answer to the review (01MBBVP2V2Q39B6WVQAPSSFKKP). No code changed in this run: each remaining item needs a person or Windows, and I have neither.

The non-Unix ignore gate on `factory::abandon_tests::a_dispatcher_beside_an_abandon_stops_it` needs the owner's OK. I see no way around it. The test needs `FactoryLock`, which is Unix-only by design, and the product answers `platform_unsupported` without it on Windows, so the test cannot run there whatever it does. The no-lock refusal is still tested on Windows by the original test. Owner: approve the gate, or say how else to cover it.

The fourth failure, `retirement_f2_initial_absence_and_preclaim_cancel_are_owned`, has no established cause. I withdraw the advice to treat one passing run as a flake. The numbered `SSH_OBSERVATION 2140 <cancelled> <step>` lines name the step where a recurrence stops. Owner: dispatch the filtered Windows run below. If it fails, read the last 2140 line (step n means step n finished) and send the ticket back. If it passes, it is a flake: record that decision, or accept the case as an unresolved follow-up.

Correction to my handoff: the ticket changes `src/factory/abandon_tests.rs`, so AGENTS.md's rule for any `src/factory/` change applies. Before `merge_approved` a person must comment the outside-the-factory run of `cargo test --all-features --locked --lib factory` and `--test cli factory::`, with the commit, tests run and skipped. In the sandbox I ran both with `MANYHANDS_REQUIRE_SANDBOX=0` (277 passed, 1 ignored; 43 passed), which is not that run. Whoever sets `merge_approved` also checks the branch's CI run first.

The filtered Windows run (owner dispatches) must select these seven tests: `factory::abandon_tests::what_stops_an_abandon_before_the_registry`, `factory::abandon_tests::a_dispatcher_beside_an_abandon_stops_it`, `repository::path_identity::tests::a_missing_root_is_spelled_through_its_parent`, `repository::path_identity::tests::a_reported_path_is_made_relative_to_the_stored_root`, `index::index_refresh_records_whether_the_registered_root_can_be_opened` (binary `cli`), `c4_conflict_abandon_frees_the_repository_and_the_divergence_remains` and `retirement_f2_initial_absence_and_preclaim_cancel_are_owned` (both `mutation_remote`).

Status: `waiting` for the owner on the gate, the Windows run and the outside-the-factory run.

— implementer, Hamilton