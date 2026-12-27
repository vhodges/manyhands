---
id: 01MAQ0SWWFC22V2RMFC3SV355Y
item_id: 01M4PB7YZMBFAFFM94AZY08HWS
created_at: 2026-12-25T16:33:34.636886589Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Fix: a new local step authoring_write_intent (LocalStep::AuthoringWriteIntent) is recorded on a step-less, state-created row right before an authoring file is written or a move's source removed (ticket save, document save and move, repair save; Repository::with_write_intent, recovery::record_write_intent). A later step is never moved back (the update only matches completed_step IS NULL). A retry is told no step (continued() is None), so replay logic is unchanged. A write refused for its path before it touched anything (InvalidPath, ExternalChange) takes the intent back (withdraw_write_intent), so those rows still close as rejected. A refused repeat of an interrupted save now leaves the row pending, with or without a context, and the record is kept and offers abandon.

Tests changed or added: tests/mutation_replay/slug_assign.rs an_edit_made_under_an_interrupted_assignment_is_not_committed_as_its_own now expects the pending row for both has_context values (the F2 known-limit test); recovery::abandoned_row_tests::a_write_intent_is_recorded_on_a_step_less_pending_row_only (new, covers record, withdraw, no regression of a later step, abandoned row); the step list test gains the new step. The F2 design's known-limit entry (docs/plans/2026-10-26-wave-03-cli-04-discussion-and-sync-design.md) is marked fixed.

Ran, under MANYHANDS_REQUIRE_SANDBOX=0, all passing: cargo fmt --check; cargo check --all-features --locked; cargo clippy --all-targets --all-features --locked -D warnings; scripts/check-toolchain.sh; scripts/check-cli-no-gpui.sh; --test e2e (5 passed); --lib repository::tests (24), repository::recovery (22), repository::bridges (11); --test local_authoring (147), mutation_relationships (28), recovery_foundation_gate (52), journal_rejection (26), mutation_bridges (168), mutation_replay slug_assign (10). The first local_authoring run had two failures (document create and move refused at the owned-path boundary stayed pending); that is what the withdraw step fixes, and the target is green after it. The whole mutation_replay target (433 passed) ran green before the withdraw change; only slug_assign was rerun after it. No SSH target was run: none of the changed areas is in the mutation_remote or cli_remote filter table. Skipped tests: the sandbox_or_skip tests skip in the worker, none of them is in the targets above that I know of.

Open point, not fixed and out of scope: the same shape may exist for repo create between creating the directory and recording repository_initialized (the ticket names it); I did not investigate it. Proposed follow-up for a person to file. Next: review.

— implementer, Hopper