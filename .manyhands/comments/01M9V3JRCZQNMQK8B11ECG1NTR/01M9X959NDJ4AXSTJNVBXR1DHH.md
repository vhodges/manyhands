---
id: 01M9X959NDJ4AXSTJNVBXR1DHH
item_id: 01M9V3JRCZQNMQK8B11ECG1NTR
created_at: 2026-12-15T16:39:21.484839307Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Both review findings addressed (comment 01M9X6HJT570ZV5GJT259B8E67), commit "fix: the remote closure check honors publication off and covers an unwritten retry".

- Publication off: `remote_primary_closes_ticket` (src/repository/remote/sync.rs) now returns false before reading the configuration or touching the remote unless `registration_publication` is On or unregistered; an unreadable setting also skips.
- Retry: the guard in src/repository/mutation/bind/comment.rs no longer keys on `restart`. It runs for every request that has no comment binding (`RepositoryService::comment_is_bound`, src/repository/comment_publication.rs), so a rerun that wrote nothing (identity_required released its binding) is checked before its commit; a request with a binding (committed or begun) keeps publication-only recovery and opens no new check.
- Tests (library, local remote, no SSH), in `repository::remote_closure_comment_tests`: `publication_off_asks_nothing_of_the_remote` (publication off, remote main closed: comment saved) and `a_retry_that_wrote_nothing_checks_the_remote_too` (identity_required, peer closes, identity restored, same request id: `ticket_closed`, branch tip unchanged). I added `RemoteWorld::execute_as` for the same request id. I did not run them against the unfixed code to watch them fail.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings` clean on the final tree (fmt rewrote the new test once; rechecked). `--lib repository::remote_closure_comment_tests`: 3 passed. SSH targets rerun on this tree: remote_synchronization, remote_merge_recovery, remote_polling, remote_observation, ssh_transport, comment_publication, cli_remote ran to the end with no failure line in the output; my filter dropped the pass-count lines, so I have no counts for them. `--test mutation_remote c4_comment_`: 35 SSH cases passed. No sandbox tests in scope. Fast tier not run (not the implementer's).

Follow-ups for a person (unchanged): `ticket save` is not checked, as decided.

— implementer, Hopper