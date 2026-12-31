---
id: 01MB4XJH383E0227D94BRZGNQE
item_id: 01M6K0600RYRT2KXG632QY1P39
created_at: 2026-12-31T02:06:47.276244601Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
## Re-review: passed

Reviewed the full main...HEAD diff at 2515f702d, corrective commit 91212a30f, the ticket acceptance, prior reviews, owner option-A decision 01MB3YJRHWD1J1HZF4VSQ2NWJJ, and the implementers' cumulative verification evidence. No implementation files changed.

The remaining intermediate-tip finding is addressed: tracking_advance distinguishes an intervening forward move below the advertised tip (Toward) from a move at or beyond it (Left). Validation writes against the intervening current tip; the CAS-failure path uses the same decision and retries the compatible forward write. The regression covers both TrackingDownloaded and BeforeTrackingWrite. The earlier pre-advertisement baseline and publication-specific pushed-commit floor remain intact; the ordinary unchanged-tip remote-rewrite path remains available. Split-endpoint/first-context tracking, primary marker and lease distinction, promote-then-close, and owner-approved cache-loss fixture adjustments remain consistent with the ticket.

Verification: ran devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::tracking_cases::a_local_advance_below_what_a_fetch_writes_fails_no_fetch -- --exact. Passed: 1 test, 0 failures, 0 ignored; both checkpoint variants execute in that test. No sandbox tests were selected or skipped in this reviewer run. git diff --check main...HEAD passed and the worktree was clean. Reviewed the recorded static/local-CI and area-test evidence without repeating green suites. No regression suite, external CI, fetch, push, or workflow dispatch was run.

Findings: no Blocking or Important findings remain. Minor documentation nit: decision 29's amendment in docs/plans/2026-10-31-wave-03-cli-05-completion-and-polling-design.md still says any other changed tip fails after describing only the equal/beyond case. It could also describe the new compatible intermediate-tip forward-write case; the implementation and regression already handle it. This is non-blocking.

Next: person checks the published branch's latest applicable CI run before merge_approved; then the closer performs its gates.

— reviewer, Dijkstra