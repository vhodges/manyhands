---
id: 01MAW7H9APSK7DDG9M5QBEHVSP
item_id: 01M6K06B7H8V7347SRM3XGV7CB
created_at: 2026-12-27T17:07:25.38231384Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Code commit 5a503bf36 on base 981131ac9.

What changed: a contained context with a publication remote and no tracking ref now has its remote branch deleted, guarded by the tip of its newest proven push (new `sync::pushed_tip_in`, which skips a branch a fetch saw gone and ambiguous or other-configuration push evidence). Both previews (closure/observe.rs, promotion/observe.rs) read it in their registry view and plan `remote_branch: true` only with it; the runner's context step records it as the record's `remote_context_oid` when no child ran and no tracking ref exists, and the existing guard path (`remote_delete_guard`, `remote_deletion_required`, delete_exact) uses it. Promotion's default `remote_delete_guard` now falls back to that recorded tip only when no context child ran. A never-pushed contained context still deletes nothing and reserves nothing. docs/RFC/cli-contract.md's known limit is amended.

Tests written first (seen failing, now passing): closure::run_tests::without_a_tracking_ref_the_proven_push_guards_the_delete (proven push guards and deletes; an intended, unproven push plans and deletes nothing; preview equals run), closure::run_tests::a_delete_guarded_by_the_proven_push_that_finds_the_branch_moved_keeps_the_context, promotion::run_tests::a_contained_context_without_a_tracking_ref_is_deleted_at_its_proven_push, and the SSH row c5_lifecycle_contained_context_without_tracking_is_deleted_at_its_push (an item sync's first push, then the close: one accepted update, a delete from that tip). Two tests that pinned the old answer were changed: promotion::lifecycle::tests::promotion_remote_delete_is_guarded_by_the_context_child_publication and closure::run_tests::a_reset_that_leaves_the_context_contained_without_tracking_reconfirms (its preview now plans the guarded delete, since the context child's push is evidence; it still reconfirms). The cache-loss rows still pass: promotion::run_tests contained_remote_cache_recovery_skips_deleted_context_child_and_does_not_remerge and cache_loss_contained_context_cleans_without_another_merge_or_child, and the c5_lifecycle_cache_loss_* cases inside the `_close` and `_promote` runs below.

Checks, with MANYHANDS_REQUIRE_SANDBOX=0, all passing: cargo fmt --check; cargo check --all-features --locked; cargo clippy --all-targets --all-features --locked -- -D warnings; scripts/check-toolchain.sh; scripts/check-cli-no-gpui.sh; cargo test --locked --test e2e. Area tests: --lib repository::closure:: repository::promotion:: repository::remote:: (1092 tests; two failed on the old answers above and pass after the fix, run by exact name); --test ticket_closure (77 SSH cases); --test document_promotion (78); --test cli lifecycle:: (38), inventory:: (6), exits:: (40), recovery_tables:: (5); --lib factory::workflow_tests, factory::agent_tests; --test remote_synchronization (70); --test remote_reservation (13); mutation_remote filters _close (178), c5_made_ready_ (27), d5_progress_a_closure (1), _promote (143); cli_remote _close (40), _promote (20). Not run: the desktop and bin unit targets (no change there), real-sandbox tests (skip in a worker; none touched). No `src/factory/` or factory CLI verb changed.

Out of scope, proposed follow-up: none needed. CI for the branch is the dispatcher's after publish.

— implementer, Hamilton