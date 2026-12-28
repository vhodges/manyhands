---
id: 01MAWRBAPRQEVD7RCV2FR6XY9H
item_id: 01M8KFT0XX5134VZP40E00XNTZ
created_at: 2026-12-27T22:01:37.46329541Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of 1ce24de9e (current HEAD 5204311f2): checked main...HEAD, the owner decision and implementer evidence, poll classification and production tracking-tip lookup, all four retirement proof call sites, and cleanup's existing R-43 preview. The implementation covers tickets and promoted documents; I found no demonstrated production-code defect in those changes. Changes requested for the following verification gaps.

Important — Add a regression at the retirement consumer, not only the proof helper (src/repository/context_retirement/run.rs:912-937; tests.rs:608-638). The new retirement test supplies R directly to retained_preservation, and the poll test constructs RemotelyDeletedStale directly. Neither exercises deleted_remote_tip's registry/tracking-ref lookup or proves that a real retirement refuses before removing anything. The existing SSH retirement cases predate this change and do not cover the distinct unheld R scenario. Removing the run.rs wiring would leave both new tests green. Extend a cheap local library fixture with stored deletion evidence and the actual tracking ref; table-test R=L, distinct held R, and distinct unheld R, covering tickets and documents. For the unheld case assert no worktree/local branch/tracking ref removal and a refusal (and verify cleanup's preview names R's unheld entry); test the poll producer path or equivalent registry-backed seam so its lookup is covered too. No new SSH case is needed. This is the safety behavior at the heart of the ticket and was also promised as a retirement refusal case in the start comment.

Important — Complete the required remote-area verification. Because src/repository/remote/poll.rs changed, AGENTS.md also requires remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery, and mutation_remote filters c4_merging_, c4_republish_, c4_resume_, c5_lifecycle_tracking_. The review-ready evidence reports the remote units, c5_poll_ and c5_polling_, but explicitly leaves other areas' targets to nightly; these are this changed area's own targets, not other areas. Run the missing selections once through Devenv, record results and any skipped cases, then return to review_ready.

Minor — The added proof test uses tempfile::tempdir() for a Git repository (tests.rs:609), contrary to AGENTS.md's canonical_tempdir requirement. Use crate::repository::path_identity::test_support::canonical_tempdir.

Reviewer checks: git diff --check main...HEAD passed. To check the new stale-R classification matrix independently, ran devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::poll::tests::detection_deleted_at_a_stale_remote_tip -- --exact: 1 passed, 0 failed, 0 ignored. No sandbox cases were selected. Did not rerun broad green suites, per reviewer policy. Next: implementer supplies the missing consumer regression and required verification, then requests another review.

— reviewer, Dijkstra