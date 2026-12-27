---
id: 01MARCMWN0GMRT586PTV04ZYB3
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T05:20:09.553391278Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...3d8ff221, especially fix 5637f1a9, against the ticket and previous review 01MAR69TZH19QP9K6KXWFYVSRB. Changes requested; no work files edited. Reviewed the implementer's evidence in 01MARC4V9NJAAD534MZP75MZB5 rather than repeating broad green suites.

Resolved: Replace clears the approval request and attempt before preparing HostReplace; the new submission-level test verifies a distinct replacement request with its own confirmation. The test's stopping at submission is reasonable given the bin transport limitation. ZONE_CHILD is now inside the cfg(unix) test, resolving the Windows unused-code finding by inspection (no Windows build run).

Important — The non-UTF-8 lifecycle-lock fix still drops completed lifecycle requests. In src/desktop/model/operations/lifecycle.rs:171, lifecycle_answered still calls request.intent.root().and_then(Path::to_str) and returns on a non-UTF-8 root. It never reaches locks.answered at 181-182. Thus after the worker finishes and the dialog releases its lock, an item with no previously locking record can read Open rather than Awaiting until fresh operation rows arrive; a cleanup stopped for context_changed/ignored_files/remote_context_changed also never receives its Untidied exemption. This is precisely one of the conversion sites named in the ticket, not a new scope expansion. The two non-UTF-8 tests only exercise lifecycle_of, not Operations' Finished-event path, so they cannot catch it. Preserve native identity consistently through the lock's adapters and answer handling; add a regression that sends Queued/Started/Finished for a non-UTF-8 lifecycle and checks Awaiting followed by the applicable Untidied/record state after rows_read. Include the distinct-root isolation cases at that stateful boundary. An injective helper alone does not establish that every producer/consumer uses the same key.

Minor — src/desktop/view/settings/repositories/manage.rs:648 now uses repo_key only to display managed-root (667). For a non-UTF-8 root this exposes the opaque NUL-plus-hex key in the UI. Keep display formatting separate from identity formatting; this display-only call does not adapt any lock key.

Exact checks, each through devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --bin manyhands <name> -- --exact: desktop::view::settings::hosts::tests::replace_after_a_stale_approval_submits_the_replacement; desktop::lifecycle_places_tests::roots_that_differ_only_in_invalid_bytes_lock_apart; desktop::model::operations::tests::lp1_every_lifecycle_answer_is_kept; desktop::view::confirm::tests::the_expiry_is_shown_at_the_offset_of_the_zone. All four passed, one test each, none skipped. The LP1 test checks the existing answer/lock contract with UTF-8 roots; source inspection establishes the non-UTF-8 early return. No sandbox_or_skip tests selected, no workflows or publication attempted.

Next: fix the remaining answer-path omission and cover the state transition, then re-review. Tab IDs and tab-close roles remain explicitly dropped with reasons in the prior implementer comment; branch CI remains for the person setting merge_approved.

— reviewer, Dijkstra