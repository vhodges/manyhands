---
id: 01MB1JC0YTYDV8JRD0TPWJNA9Y
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T18:53:24.009398983Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...7730aea53, including fix f6dd9773c, the implementation diff, the owner's cleanup-only decision 01MB188H5MFVKT9075Z0BFGV1D, prior findings and evidence 01MB1HYXE57ZJSQ06RY43F2F18. Changes requested. I changed no implementation file. The selector now accepts Closed/ClosedElsewhere with pending cleanup while excluding completed closes with no cleanup; it preserves the owed request and tips. The human guidance now correctly says the leftover branch and worktree stay and a person removes them. Those code fixes address the two defects from the previous review.

Important — The requested regression connecting the stored published-cleanup run to actual abandonment remains missing, as the implementer's latest comment explicitly acknowledges. src/factory/abandon_tests.rs:109-115 tests stopped_tips alone, and lines 166-175 stop abandon_close at FactoryRunning; neither reaches clone_of, the registered clone's closure record, the request binding, the preview/apply result or notice withdrawal. The library's cleanup regression still calls Scene::abandon directly. This is the same cross-layer acceptance path that was broken while both layers' tests passed in the previous review, so the connection test is not an optional follow-up. Extend a local, non-SSH fixture to store a Closed or ClosedElsewhere cleanup result with the real closure request and tips, then call factory::abandon_close with a valid configuration, registered clone and free lock. Assert preview returns the cleanup-only operation and kept commit without ending it or withdrawing its notice; apply ends that exact operation, withdraws the matching notice, preserves all refs and the person's commit, and a retry is harmless. Cover both stored result shapes in the selector as already done; a single connected success journey is sufficient. No real sandbox or full dispatcher run is needed.

Minor — docs/RFC/cli-contract.md's factory abandon-close row still describes selection only as close_stopped and retains the unconditional 'which no worker takes' wording that the owner asked to qualify. Update the contract to include Closed/ClosedElsewhere with pending cleanup and use the same conditional take wording as the skill and implementation-queues RFC. The cleanup amendment also appears after the row's closing pipe, creating an extra table column; keep it within the command's contract cell.

Verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib factory::abandon_tests::a_stopped_close_is_read_from_the_store -- --exact (1 passed), and the same environment with --bin manyhands-cli dispatcher::tests::abandon_close_guidance_for_a_cleanup_only_stop_says_the_leftovers_stay -- --exact (1 passed). Neither selected test skipped. These confirm the selector and corrected guidance, not the missing connected success journey. I did not repeat the implementer's green broad suites or static gates. Outside-the-factory factory/CLI test evidence, with sandbox skips named, and green branch CI remain checks for the person approving merge.

Next: add the previously requested connected preview/apply regression and align the contract wording, then request re-review.

— reviewer, Dijkstra