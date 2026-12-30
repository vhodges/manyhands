---
id: 01MB1FRX486HVNBM65PYRV6Q68
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T18:07:35.341872806Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done on the owner's option 1 and its four additions (comment 01MB188H5MFVKT9075Z0BFGV1D), commit 62e879b65.

**1. What the stopped cleanup holds (measured, in `factory_close_tests::a_cleanup_stopped_after_the_primary_was_published`).** A close cancelled after its checkpoint, a person's push to the published ticket branch, the same request: record at step `published`, cleanup `remote_context_changed`, no reservation held. `poll once` answers ok, a write on another ticket answers ok, so the recovery skill's "busy / recovery_required" does not hold for this stop. A new request (new ID, same tips) does not replace the record, though `remote_context_changed` is `supersedable`: it answers `recovery_required` and writes no closure record. So supersession does not end it cleanly, and the verb is needed. The verb holds nothing to release; it ends the record and its parent row.

**2. Proof of publication.** The verb ends a cleanup-only stop only when the step is `published`, the cleanup is `remote_context_changed`, and the primary child's own record is complete with its authority. Any other cleanup stop (`context_changed`, `ignored_files`, remote deletion failures) and any unproven or unverified push stays `already_applied` (new row `a cleanup stopped for another reason`). It moves no ref.

**3. The commits.** The answer has `cleanup_only` and `kept_commits` (oid, summary; at most 20, newest first): the commits of the published ticket branch, as the clone last saw it (its tracking ref), that the clone's primary lacks. The test pins the person's commit. The human output lists them with a note: file a new ticket or merge the branch by hand; nothing deletes them. The `close:` notice (no commit IDs, by its rule) now says that for a cleanup stopped by a person's push the abandon's answer names them and how to bring them in. The schema, fixture, RFC (cli-contract, implementation-queues, git-workflow) and the skill (installed copy refreshed) say the same. No `merge_approved` is needed again: the ticket is closed on the published primary.

**4. Leftover local branch and worktree.** They stay. `context retire` refuses them (`external_change`) while the published branch holds a commit the clone's branch lacks (pinned in the test, with the worktree, the local branch and the person's commit still there). I did not find a path that makes retire accept them after a hand merge into main (one attempt, a poll, still refused), so the docs say a person removes them in the factory's clone.

**Checks** (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy all-targets -D warnings, check-toolchain, check-cli-no-gpui all clean; `--test e2e` 5; `--lib factory` 273 (1 ignored); `--lib skills::` 4; `--lib repository::closure` 310; `--lib repository::mutation` 238 (includes the extended row and `a_factory_close_abandoned`, nine rows); `--bin manyhands-cli` 420 (one run showed 1 failure of 420 under load that I did not catch; the rerun passed 420, and the one test I changed there was the golden); `--test cli` 564; `mutation_contract` 54; `read_contract` 76; `ticket_closure` 77; mutation_remote `_close` 178, `c5_made_ready_` 27, `d5_progress_a_closure` 1; cli_remote `_close` 40. Skipped: the sandbox_or_skip tests, which skip in a worker. Fixed on the way: `tests/cli/factory.rs`'s no-stopped-close case now expects the two new data members.

This ticket changes src/factory/ and the CLI's factory verbs, so those tests need running outside the factory before approval. Not done: an end-to-end test of the verb over a registered factory clone with a cleanup-only stop (follow-up for a person to file, if wanted).

— implementer, Hamilton
