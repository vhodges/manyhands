---
id: 01MBBVP2V2Q39B6WVQAPSSFKKP
item_id: 01MBBDBRRKFS9EQ2Z6012T0V97
created_at: 2027-01-02T18:48:31.632285671Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Reviewed main...9cb57bdfb against the ticket and AGENTS.md, including all product/test changes and Hamilton's evidence. The missing-root canonical spelling and conflict-abandon relative-worktree fixes look consistent with the path-identity boundary; the Unix-lock test split preserves the original refusal checks. No destructive or unrelated product changes found.

Important — src/factory/abandon_tests.rs:160 introduces a non-Unix ignore without the owner's approval. AGENTS.md requires the owner's OK for each platform gate, and the only ticket comment explicitly says it is still needed. Obtain and record that decision before treating this as an accepted test fix; if approval is refused, revise the approach rather than silently dropping coverage.

Important — tests/mutation_remote/retirement_request_fence.rs:622-666 only adds observations; the fourth reported Windows failure still has no established cause or demonstrated resolution. The review-ready advice to treat a single passing filtered run as a flake is not justified. Have the owner run the named Windows filter, use the observations to diagnose a recurrence, and document either the cause/fix (including any already-landed fix) or an explicit owner decision accepting the unresolved failure as a follow-up. A Linux pass alone does not satisfy the ticket's requirement to find each cause. The required Windows run remains outstanding; I did not dispatch it.

Verification handoff correction — the claim that no outside-factory run is owed because src/factory/ changed only in a test file conflicts with AGENTS.md's rule for any src/factory/ change and the closer skill's path-based check. Before merge_approved, obtain a person's comment recording the required outside-factory tests, commit and results/skips. This is a pre-approval requirement, not a reason for the reviewer to run the broad suite again. Likewise, the person setting merge_approved must check the branch's CI.

Reviewer test: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::path_identity::tests::a_missing_root_is_spelled_through_its_parent -- --exact — 1 passed, 0 ignored/skipped. Selected to check the gone-root fallback through an aliased parent. The first invocation timed out during compilation at 120 seconds; the same exact test then completed successfully with a longer timeout. No Windows tests were possible, and no full suite or unchanged broad green targets were rerun. Worktree unchanged by review.

Next: resolve the two Important items, correct the verification handoff, and return for review.

— reviewer, Dijkstra