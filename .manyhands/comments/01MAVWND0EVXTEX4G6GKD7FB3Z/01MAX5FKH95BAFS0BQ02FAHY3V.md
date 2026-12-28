---
id: 01MAX5FKH95BAFS0BQ02FAHY3V
item_id: 01MAVWND0EVXTEX4G6GKD7FB3Z
created_at: 2026-12-28T01:50:47.126814474Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Base 6ab9d59b8. Commits 7c5c5193f and the one after it.

What changed: a poll that finds no main on the remote now reads the primary's publication evidence, the same primary_publication_evidence that repo sync uses (made pub(super)), through a new RepositoryService::absent_target_state in src/repository/remote/poll.rs. Never published is `unpublished`; a tracking ref or published marker (published then deleted) keeps `remotely_deleted`; unreadable evidence or lost history stays `history_unknown`; a context still reads its fetch evidence. absent_tracking_state now takes the evidence itself, not an Option. The guidance is PollDisposition::guidance_for(primary): for the primary's unpublished it says "The primary branch is not published yet; repo sync publishes it." and the context text is unchanged. The CLI poll report uses it for a target that names a ref and has no kind or item (PollTargetDisposition::guidance_for). The JSON disposition code is the existing `unpublished`; no schema change. Skills: getting-started and the unpublished row of poll-results.md say `unpublished`, installed copies refreshed with skills install.

Tests: poll_tests absent_primary_is_unpublished_only_when_never_published (never published, tracking ref, marker, context unchanged, guidance words) and the reworked absent_target_is_classified_from_its_publication_evidence; CLI polling_tests the_primary_s_unpublished_guidance_names_repo_sync. The e2e new_repository journey asserted history_unknown for the first poll (a changed answer); it now asserts unpublished. No new SSH case.

Ran (through devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo check --all-features, fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: all pass. cargo test --locked --test e2e: pass (5). Area tests, all pass: --lib repository::remote:: (526), --lib repository::mutation (234), --lib skills:: (4), --bin manyhands-cli (418, after a fix), tests remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery, mutation_contract, mutation_replay, mutation_confirmation, cli; SSH case filters mutation_remote c5_poll_ (and c4_merging_) and cli_remote c5_polling_ (23 cases): pass. The first --bin manyhands-cli run failed every_disposition_prints_the_domain_s_guidance (my first CLI condition also matched a malformed target; fixed to require a named ref) and interrupt::a_quit_in_the_login_window_ends_the_process_after_the_window, which failed under load and passes alone, unrelated. Real-sandbox tests (sandbox_or_skip) skipped as the worker's sandbox requires. The src/bin/manyhands-cli change is to a poll report, not the factory, agent or queue verbs.

Next: review; the branch's CI run is checked by whoever sets merge_approved.

— implementer, Hopper