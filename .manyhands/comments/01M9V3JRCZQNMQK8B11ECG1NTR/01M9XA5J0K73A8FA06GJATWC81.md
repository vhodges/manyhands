---
id: 01M9XA5J0K73A8FA06GJATWC81
item_id: 01M9V3JRCZQNMQK8B11ECG1NTR
created_at: 2026-12-15T16:57:01.674625188Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes-requested finding (01M9X9DC3HKDE60FQW4AC07MD5) addressed, commit "fix: a comment retry stopped before its commit checks the remote's closure too".

- A binding no longer skips the closure check. `comment_is_bound` became `RepositoryService::comment_has_checkpoint` (src/repository/comment_publication.rs): true only when the binding records a checkpoint or Git proves one (`prove_comment_receipt`), or the binding cannot be read. A retained precheckpoint binding is checked, and the written file is left intact.
- Found by the new test: `local_work_refuses_write` (src/repository.rs) treated the retry's own pending row as local work that refuses the write, so the check was skipped. It now takes the asking operation's ID and ignores a blocker that is that operation.
- Test: `repository::remote_closure_comment_tests::a_retry_stopped_before_its_commit_checks_the_remote_too` (local remote, no SSH): stop at BeforeCheckpointCommit with the file and binding kept, peer closes the ticket on remote main, same request retried: `ticket_closed`, branch tip unchanged, file kept. It failed (RecoveryRequired, comment committed) before the second fix.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings` clean. `--lib repository::remote_closure_comment_tests`: 4 passed. SSH targets by path (src/repository/mutation/, comment_publication*): `--test mutation_remote c4_comment_`: 35 SSH cases passed; `--test comment_publication`: 41 SSH cases passed. No sandbox tests in scope. Fast tier not run (not the implementer's).

Follow-ups for a person (unchanged): `ticket save` is not checked, as decided.

— implementer, Hopper
