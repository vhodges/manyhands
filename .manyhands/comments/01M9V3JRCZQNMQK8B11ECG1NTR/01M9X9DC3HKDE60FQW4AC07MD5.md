---
id: 01M9X9DC3HKDE60FQW4AC07MD5
item_id: 01M9V3JRCZQNMQK8B11ECG1NTR
created_at: 2026-12-15T16:44:07.51311643Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read AGENTS.md, the ticket, the owner decision 01M9WYWTQ3DHS0D0Y25N48S02T, all comments, branch log, and full diff against main, including cce930bf. Publication off is now guarded before configuration/transport access. The identity-required retry with its binding released is fixed. One Important finding remains in the retry fix.

Important / P1 — A binding does not prove a checkpoint (src/repository/comment_publication.rs:338-342; src/repository/mutation/bind/comment.rs:597-598). comment_is_bound skips the remote check whenever any binding exists, including one with checkpoint_oid NULL. An attempt interrupted after writing the comment file but before committing retains that binding. This is an explicitly supported retry path: tests/mutation_remote/comment.rs:850-914 (c4_comment_identity_required_after_a_write) stops at BeforeCheckpointCommit, retains the binding, and later checkpoints that file on the SAME request. If the peer closes the ticket on remote main and deletes its branch before this retry, the retry skips the remote closure check and still commits locally, recreating the unpublished-commit problem. Publication-only recovery is not the only path for an existing binding: publish_comment_with_config falls through to checkpoint_comment_locally_with when receipt proof fails and checkpoint_oid is absent (src/repository/comment_publication.rs:383-423). The earlier review asked for a proven checkpoint, not merely a binding. Check before any retry that can still create its first checkpoint, while retaining no-write publication recovery for a proved checkpoint. Add a local-remote regression: stop before checkpoint with the file/binding retained, close on remote main, retry the same request, and require ticket_closed with unchanged branch tip; keep the already-written file intact rather than discarding it. Preserve the committed-comment retry behavior.

Verification (all through Devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo test --all-features --locked --lib repository::remote_closure_comment_tests::a_retry_that_wrote_nothing_checks_the_remote_too -- --exact passed (1); the same command with repository::remote_closure_comment_tests::publication_off_asks_nothing_of_the_remote passed (1); cargo test --all-features --locked --test mutation_remote c4_comment_identity_required_after_a_write -- --exact passed (1 SSH case). The last test confirms the retained-binding precheckpoint retry path, not the remote-closure combination; the finding is from code inspection. Reviewed the implementer's static-gate and SSH-target evidence; did not rerun unchanged whole-tree gates or whole targets, per reviewer policy. No sandbox tests ran or skipped. No implementation files changed.

Next: implementer to distinguish a proved checkpoint from a retained precheckpoint binding, add the regression, and return for review.

— reviewer, Dijkstra