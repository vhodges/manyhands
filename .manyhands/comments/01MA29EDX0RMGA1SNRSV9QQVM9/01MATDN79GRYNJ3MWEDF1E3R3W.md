---
id: 01MATDN79GRYNJ3MWEDF1E3R3W
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T00:15:56.355330857Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented option A (the owner's answer, comment 01MAT2Q1Y1NS7EG839EMR2PVP0). Commits d1a909a58 and the style follow-up on this branch.

What changed
- `repo sync` against a remote that never had the primary now publishes the local main as the first publication (plan_clean_integration in refs.rs: Primary target + no remote tip + NeverPublished evidence gives final=local, push_needed). Evidence for the primary (`primary_publication_evidence`, sync.rs): history-lost flag -> HistoryUnknown; a tracking ref refs/remotes/<remote>/<main> -> ObservedPublished (fetches never prune, and a verified first publication now creates that ref, `advance_tracking_to_authority`); neither -> NeverPublished. So a main that was seen or published and later deleted is never recreated silently. No schema migration: the tracking ref is the record. (Design note: this is weaker than a registry row if someone deletes the tracking ref by hand; a lost registry is covered by the history flag.)
- The sync and operation records accept a push checkpoint with no fetched primary for a primary-target operation (reservation.rs checkpoint validation, state.rs row validation).
- A refusal with PrimaryMissing (a main the remote lost) now ends its operation like HistoryUnresolved, so no `fetch_observed` row is left and later syncs are not `busy`; the answer stays `invalid_configuration` (bind/sync.rs own_end).
- Skills (getting-started step 6, recovery "Resume") say a sync publishes first main; installed copies refreshed.
- Not changed: the first `poll once` of an empty remote still reports `refs/heads/main` as `history_unknown` (verified in the journey). Proposed follow-up: report it as unpublished.

Tests
- e2e `new_repository::a_new_repository_is_shared_without_git` (was the documented-way journey that pushed with Git): reproduced first (repo sync -> invalid_configuration with a stuck operation), now: repo sync publishes main, `operation list` empty, next poll reads main `current`, `ticket close` publishes; then the server's main is deleted and `repo sync` answers invalid_configuration, publishes nothing, leaves no operation.
- Unit: refs_tests (clean_primary_graph_table, primary absence by evidence), sync_tests (`primary_absence_means_never_published_until_a_fetch_has_seen_it`).

Checks run (all through devenv, MANYHANDS_REQUIRE_SANDBOX=0)
- fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: pass.
- `--test e2e` (without --all-features): pass. Also passed with --all-features.
- Area tests, all pass: --lib repository::remote:: (518), --lib repository::mutation, --lib skills::, --test cli skills::, mutation_contract, mutation_replay, mutation_confirmation, remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery; mutation_remote filters c4_merging_, c4_republish_, c4_resume_, c5_lifecycle_tracking_, a_resume_, c5_cancel_; cli_remote filters c5_polling_, interruption.
- mutation_remote `c5_poll_`: 88 pass, 2 FAIL: c5_poll_once_busy and c5_poll_once_busy_beside_a_lifecycle_child (recovery actions [RequestRetry, OperationShow] where the test expects [RequestRetry]). Both fail the same way on an unmodified archive of main in this sandbox (rebuilt and run separately), so they are not from this change; they need a look outside the factory.
- Not run: the real-sandbox tests that skip in a worker, mutation_remote/cli_remote filters of areas this change does not reach (mutation_remote `c4_comment_`, `retirement_` etc.), the CI run (the dispatcher publishes after review_ready).

Next: review, then the person checks the branch's CI run.

— implementer, Hopper