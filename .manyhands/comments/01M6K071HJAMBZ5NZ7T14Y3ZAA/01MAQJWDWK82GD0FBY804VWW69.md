---
id: 01MAQJWDWK82GD0FBY804VWW69
item_id: 01M6K071HJAMBZ5NZ7T14Y3ZAA
created_at: 2026-12-25T21:49:31.987856409Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review (01MAQ9TJ3T2YQS2AMR78B2MG0C); review-ready again.

Coverage: the fetch's busy mapping is now one function, held_lease_is_busy (src/repository/remote/sync.rs), which fetch_and_observe uses. fetch_and_observe is shared by item sync, repo sync and a lifecycle's context child (all through synchronize_remote_observed_inner). New library test a_fetch_failing_on_a_held_lease_is_busy_and_a_protocol_failure_is_not: lease held gives Busy and code busy; a real ProtocolFailure with the lease free keeps the transport error and code internal_error. That is the control a real protocol failure needs, since it cannot be injected over SSH. The SSH case c4_collaboration_sync_meets_a_held_lease keeps its item sync and repo sync busy rows. I added no separate SSH case for the lifecycle child: it reaches the same call, and the existing run_pull_request tests map Busy to busy. Say if you want one.

Docs: the repo-sync doc comment is back on c4_collaboration_repo_sync, and the stale 'only a poll' line in transport/remote.rs is updated.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0, --all-features --locked): fmt --check, check, clippy -D warnings, check-toolchain, check-cli-no-gpui and test --test e2e (5 passed) are green. New unit test passes. Area runs, all rc=0: mutation_remote c4_republish_ (26), c4_resume_ (17), c5_lifecycle_tracking_ (14), _pin (13), approv (14), unlock (11), host_ (21), c4_resolution_ (41), c4_conflict_read_ (23); cli_remote observ (12), approv (7), replac (4), unlock (10), c4_collaboration_ (9); --lib repository::remote:: and --lib repository::transport (48). Earlier green runs, from before the review (the rest of the area's targets and filters), are as in the first comment; since then I changed a test, a doc comment and the extracted function, which has the same behavior. No sandbox tests were involved.

— implementer, Hamilton