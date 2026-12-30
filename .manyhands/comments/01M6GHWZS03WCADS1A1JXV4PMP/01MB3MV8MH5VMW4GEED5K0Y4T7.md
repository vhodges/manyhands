---
id: 01MB3MV8MH5VMW4GEED5K0Y4T7
item_id: 01M6GHWZS03WCADS1A1JXV4PMP
created_at: 2026-12-30T14:14:44.259936301Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. A synchronization row that holds the repository's reservation, whose named holder is not live (attribution.live false, and not this process), that is no comment's and that `reservation::abandonable` accepts, is now listed with next_action `resume` (src/repository/read/status.rs, `left_held`; no new contract value). The desktop (src/desktop/model/operations/pending.rs, `abandon_offered`) offers Abandon for exactly such a row (remote synchronization, reservation-holding state, next_action resume, live false) beside the Resume it already offered; a live holder's row has no next action and gets neither; an interrupted or failed row gets no Abandon.

Decisions: a row naming no holder, or this very process, is not offered (a same-session sync may be at work; the ticket is about after a restart). A comment's synchronization stays unoffered (its submission takes it up).

Tests added or changed: `abandon::a_held_synchronization_whose_process_ended_is_listed_resumable_and_abandoning_it_frees_the_repository` in tests/mutation_confirmation/abandon.rs (a reconciling row of a live pid lists no action; of a dead pid lists resume; another share is busy; the confirmed abandon ends it; another share then reserves); `resume_is_offered_for_a_local_operation_and_a_synchronization` in src/desktop/model/operations_tests.rs (the pinned `!abandon_offered(&remote)` kept for a row with no liveness, and the held, live and stopped cases added).

Checks, all green: cargo fmt --check; cargo check/clippy --all-targets --all-features -D warnings; scripts/check-toolchain.sh; scripts/check-cli-no-gpui.sh; desktop release clippy; `cargo test --locked --test e2e` (5 passed); area tests: --lib repository::read (97), --lib repository::bridges (11), --lib repository::remote:: (all passed), --test read_boundary, read_comments, read_contract, read_credentials, read_items, read_relationships, read_repository, read_status (31, after a first run showed `a_remote_operation_about_an_item_names_it` listing resume for a row of the test's own process, which led to the this-process exclusion), mutation_relationships, mutation_bridges, mutation_confirmation (194 passed), --bin manyhands desktop::model.

Run with MANYHANDS_REQUIRE_SANDBOX=0, so tests that begin with sandbox_or_skip skipped. No SSH-harness case was run: the change reads the registry only. No change under src/factory/ or the CLI's factory verbs. Not covered: a desktop view test of the button (behavior is in the model test). Merge of main was not redone this run.

— implementer, Hopper