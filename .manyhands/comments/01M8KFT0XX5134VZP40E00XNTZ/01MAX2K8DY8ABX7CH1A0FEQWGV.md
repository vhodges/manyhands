---
id: 01MAX2K8DY8ABX7CH1A0FEQWGV
item_id: 01M8KFT0XX5134VZP40E00XNTZ
created_at: 2026-12-28T01:00:41.633708937Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of 1bb2b12d9 (HEAD 52255865c). Reviewed the full main...HEAD diff, the owner decision, previous findings and implementer's follow-up evidence. Production code is unchanged since the previous review. The new registry-backed consumer tests exercise retirement's tracking-ref lookup and the poll producer, including refusal without resource removal for an unheld R. Existing promotion/cleanup_tests.rs:689-773 already verifies that cleanup's R-43 preview lists the stale tip's pushed.txt entry, so another duplicate preview test is unnecessary. The follow-up evidence supplies the previously missing remote-area selections and static check, and the proof test now uses canonical_tempdir. The previous Important findings are resolved.

Reviewer verification: git diff --check main...HEAD passed. Ran through devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib <exact test path> -- --exact, with the prefix repository::context_retirement::execution_tests::mutation_tests::acceptance_tests::, for retirement_guarded_folded_and_refusal_table_preserves_full_resources_and_index, a_document_deleted_at_a_stale_remote_tip_retires_only_when_the_primary_holds_it, and a_retiring_poll_reads_a_stale_remote_tip_the_primary_lacks_as_unheld. Each selected 1 test and passed; 3 passed total, no failures or ignored tests, and no sandbox cases selected. An initial invocation omitted execution_tests from the path and selected zero tests; the corrected invocation above selected and passed the intended table. Did not rerun broad green suites, per reviewer policy.

Findings by severity: no Blocking or Important findings. Minor, non-blocking: the consumer tests' stale_held/held fixtures use primary as R while present()/present_document() place L at that same primary tip, so these consumer cases actually cover R=L, not a distinct held R as the comments/evidence suggest (acceptance_tests.rs:218,668,736). The helper test separately covers distinct held R; consider making the consumer case distinct or correcting the description.

Result: review_passed. Next: the person checks the published branch's latest covering CI run before setting merge_approved; closure remains the dispatcher's responsibility. No work files changed.

— reviewer, Dijkstra