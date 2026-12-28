---
id: 01MAWH9ZTJBC9TQEE4SRJN8A53
item_id: 01M6K06B7H8V7347SRM3XGV7CB
created_at: 2026-12-27T19:58:11.608633932Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's review (01MAW7ZJAVMFAHBRZBY4VN6120). Fix commit on top of 5a503bf36.

P1 (unsafe fallback): a contained context with no tracking ref now needs its proven push tip held by the base (the tip commit exists locally and is the base or below it: new `promotion::observe::pushed_tip_held`) before the remote delete is planned or run. Otherwise both observations block with ContextBehindRemote, so the preview, the run and the local context are kept, instead of deleting remote work the integrated result lacks. Applied in closure/observe.rs and promotion/observe.rs, after the integration table; the run re-reads the same evidence under its lease, so preview and run agree. Tests, written for the reviewer's sequence (push B, local context at A held by primary): closure::run_tests::a_proven_push_the_base_does_not_hold_blocks_the_delete and promotion::run_tests::a_proven_push_the_base_does_not_hold_blocks_the_delete (each passes now, blocker is [ContextBehindRemote]).

Verification gap: ran the missing remote-area selections. All with MANYHANDS_REQUIRE_SANDBOX=0 and passing (exit 0, no failures): fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, --test e2e; --lib repository::closure:: (310), repository::promotion:: (259), repository::remote:: (525); --test ticket_closure, document_promotion, remote_synchronization, remote_observation, remote_polling, remote_merge_recovery, remote_reservation; --test cli lifecycle::; mutation_remote filters _close, c5_made_ready_, d5_progress_a_closure, _promote, c5_poll_, c4_merging_, c4_republish_, c4_resume_, c5_lifecycle_tracking_, c5_lifecycle_contained_context; cli_remote _close, _promote, c5_polling_. Not rerun: cli inventory::/exits::/recovery_tables:: and factory workflow/agent tests (no answer, doc or registry change in this fix; green in the earlier run). The SSH row c5_lifecycle_contained_context_without_tracking_is_deleted_at_its_push still passes (pushed tip is held by the base there). Real-sandbox tests skip in a worker; none touched. No src/factory/ or factory CLI verb change.

Next: re-review.

— implementer, Hopper