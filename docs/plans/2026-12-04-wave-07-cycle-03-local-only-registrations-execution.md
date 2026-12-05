# Wave 07 Cycle 03 Execution Ledger

Ticket vh-fz92n (`01M91AM0JEM7MB1FCV6CQ8P1WB`), worktree `.manyhands/worktrees/01M91AM0JEM7MB1FCV6CQ8P1WB`, branch `manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`. Plan: managed document `01M91G3K51TEP8H78KKF22KPPK` at `8780fdbd`; design `01M91G3JD9RBNV49XDQ7Z8KM7V` at `8b77261c`; Cycle document `01M91G3HP4PRB8HNGCWMNCZ2T2` at `699d0342`. The controller's working files (task briefs, reports, review packages, the full Task 0 tables) are in the git-ignored `.superpowers/sdd/2026-12-04-wave-07-cycle-03-local-only-registrations-implementation/`.

## Approval

The owner approved the three documents at revision 4 on 2026-12-04 without a further review round (Cycle document decision 11), approved the named edits E-1, E-2 and E-4 to E-18, chose subagent-driven execution (implementer `cycle-implementer`, Sonnet 5.5 at high effort; Opus 5.5 for Task 3's design checkpoint and the final review) and authorized implementation. Recorded on the ticket in comment `01M91RPFFY34ZV2EXVM7Y9G4N6`.

## Task 0

- Merge: `origin/main` `cb3721d7` was already in the branch (merged at `ef83bebd` during planning); `git merge origin/main` was a no-op. `HEAD` before and after: `3bb3c364`. `git merge-base --is-ancestor origin/main HEAD`: yes. Worktree clean.
- Step 2 (references): every name, path and line of Baseline Facts 1 to 23 and Parts A to G holds at `3bb3c364` (source identical to `ef83bebd`; the commits since add only comment files), about 105 rows. Line drift only: `enable_recorded` starts about 6703; `recorded_effects` about `bind/mod.rs` 1074; `FieldValue::Flag` about `identity.rs` 137.
- Step 3 (module paths and test names): 16 module paths, about 35 existing tests and 16 new tests confirmed, with their exact filters (workspace `task-0-references.md`). Corrections: the release tests are `repository::context_release::tests`, whose `Fixture` is private (copied, not imported, for `context_materialize_tests`); the CLI's human tests are `human::tests` and the catalog's `catalog::tests` (`--bin manyhands-cli`); `outcome_tests.rs` has six tests over `ResultCode::ALL`, not three; `cli_v1/repo_create_prepare_text.txt` is pinned by `tests/cli/human.rs` `repo_create_human_prepare_preview` (about 482).
- Step 4 (command sweep, U-3): `ContextPrepare`'s value fits `ContextMaterialize` in all ten `command.rs` tables, the five outside, `HOMES` and the conformance row. No misfit.
- Step 5 (match sweep, U-2, U-5): compile-forced arms beyond the design's list: `read/mod.rs` about 294 for the new `RepositoryErrorKind`; `outcome_tests.rs` `KINDS` (40 to 41) and its kind count; six `ContextIntent` arms in `src/repository.rs` and `bind/ticket.rs`; two `CommentPublicationState` arms in `bind/comment.rs`; `RemotePollError` arms in `poll_convert.rs`, `bind/poll.rs`, `remote/history.rs`, `remote/poll.rs`. No test matches `CommentPublicationState` exhaustively, so E-15 is empty. `tests/remote_polling.rs` has two exhaustive `PollIneligibility` matches (about 1758, 1841), both E-17.
- Step 6 (counts, U-6, U-7, U-10, PG14): the four recovery rows' verbs are in the families the design names. Count changes when `publication_off` joins: C2 union 54 to 55 (57 to 58 with the CLI's), `AUDIT_F2` gains the code; C4 union 50 to 51 (52 to 53); C5 union 48 to 49 (51 to 52); C5 row cells `document promote` 42 to 43, `ticket close` 44 to 45, `ticket withdraw-closure` 43 to 44, `poll once` 30 to 31; C3 and `authoring_exits.rs` unchanged; the code joins as an explicit term, not a new audit group (`groups.len() == 10`). No per-item reader of an unfinished retirement exists (U-10); every retirement table is deleted by `repo remove` or makes it fail, so none attaches to a reused id. An off registration holds no setup record (PG14).
- Step 7 (ways in): every Carries command and every front-end library entry is covered by a row of PG1 to PG15 or touches only local rows. Wording gaps recorded as rulings 0-9.
- Step 8: no CI test list changes.

### Pre-flight scan

The table of task pairs and per-task consistency is in the workspace `preflight.md`; every pair is consistent apart from the rulings below.

### Rulings

- Ruling 0-1: Task 3 runs in two dispatches: 3a writes the tests, their red runs and the Step 2a checkpoint into the workspace's `task-3-checkpoint.md`, commits the tests and stops; an Opus checker reviews the checkpoint; the orchestrator approves it, copies it here and posts it on the ticket; 3b resumes the implementer for Steps 3 to 5 — implementers never edit the ledger, and the approval must precede code — cost if wrong: one extra dispatch.
- Ruling 0-2: Tasks 4 and 5's checkpoint records go in their report files and are copied here — same reason — cost if wrong: none.
- Ruling 0-3: Task 10 edits `docs/RFC/*.md`, `docs/research/wave-03-api-audit.md` and both skill trees on the ticket branch, as Wave 06 Cycle 05's Task 14 did — precedent — cost if wrong: the amendments move to their own document saves.
- Ruling 0-4: AGENTS.md's Testing Strategy and the plan's Global Constraints govern over the SDD template's "full suite before committing": exact-name tests between steps, the tiers once at Task 11 — cost if wrong: none.
- Ruling 0-5: "The most capable model" is Opus 5.5 — the session's model, used for this role in earlier Cycles — cost if wrong: a re-run.
- Ruling 0-6: `host observe`'s refusal goes in `Host::read` (`bind/host.rs` about 218), which resolves the root and reads the configuration for `observe_host`, `host approve` and `host replace` alike, right after `resolve_root` — `observe_host` does not resolve the root itself; for approve and replace it is a second line behind the gate — cost if wrong: none, approve and replace never reach it.
- Ruling 0-7: `refuse_closed_ticket` returns early unless the target is a ticket being edited; for `Materialize` it gains its own path: the holds (records and the poll's materialization) for both kinds, the ticket guard and the branch-tip closure for a ticket — the design's Part D item 3.1 applies the holds to documents too — cost if wrong: a document's materialize would skip its holds.
- Ruling 0-8: no new retirement reader (U-10): an unfinished retirement holds every call on the item through its pending `retire_context` local row, which `begin_lifecycle` already refuses, so P7's retirement row asserts that existing hold's answer — the hold exists; a second reader would duplicate it — cost if wrong: a reader to add if the row's hold proves narrower.
- Ruling 0-9: PG14 also covers `repo setup-cancel` (no setup record to cancel), and PG15's list is read with two notes: `cancel_setup` is reached only through a setup record, which an off registration never holds, and `synchronize_remote` from a comment only after `NotRequested` would have stopped it (PG10); the desktop's `resume_remote_polling_after_recovery` and `cancel_remote_operation` touch only local rows (PG11's kind of bookkeeping) — wording only; the design text is amended at closure — cost if wrong: a row to add.
- Ruling 0-10: Task 8 adds a human renderer for `context materialize`'s answer (`MutationDataDto::Context` has none in the CLI) — needed for the verb's human output — cost if wrong: none.
- Ruling 0-11: `RepositoryErrorKind::PublicationSettingDiffers` goes last in the enum, since `tests/comment_publication.rs` casts the kind to a number — cost if wrong: renumbered casts.
- Ruling 0-12: E-4's text golden: `help_root_text.txt` lists verbs only, so Task 2 changes only `help_root.json`, and Task 8 both — cost if wrong: none.
- Ruling 0-13: Task 7 runs the `HOMES == bound` test in each of the four conformance targets by exact name, not only the bridges one — all four assert it — cost if wrong: none.
- Ruling 0-14: P5's "`operation list` is empty" is asserted after the comment's index hand-off, since a completed `comment_registration_pending` row still lists until then — cost if wrong: none.
- Ruling 0-15: callers that pass `Publication::On` include `setup/test_world.rs` about 254 (`reconcile_registration`), `enable_with_slug_prefix` about 5678 (`enable_direct_with`), and `enable_with_identity_config_for_testing` about 6639 and a test about 14311 (`enable_with_identity_provider`) — compile-forced — cost if wrong: none.
- Ruling 0-16: `synchronize_comment_receipt` reads the child's authority before its containment check; `NotRequested` is decided right after that read (no remote row, registration off) and before the containment check, as design Part C item 1 requires — the order of the code — cost if wrong: none.

### Task 0 status

Complete. Next: Task 1.

## Task 1

- Commits `202c1fb7..7dba3fce` ("repository: the registration's publication setting"). Implementer `cycle-implementer` (Sonnet 5.5, high).
- Tests, each red then green by exact name: `repository::discovery::tests::repository_publication_migration_adds_the_column_once`, `repository::publication::tests::of_reads_on_off_and_unregistered`, `repository::publication::tests::the_setting_survives_refresh_and_rebuild`, and E-1's `repository_enablement registry_creates_repository_and_discovery_metadata_schema`. Static gates clean.
- Review (Sonnet): spec compliant, task quality approved; no Critical or Important. Minor notes carried forward: `registration_publication` answers `Ok(None)` for a root it cannot canonicalize and `index_unavailable` when the index is degraded, which Task 3's gate must not read as "publication on" for a registered root (Task 3); nothing yet pins that `reconcile_registration`'s `UPDATE` leaves an off row off (Task 2's re-enable rows); `Publication` derives `Hash` (harmless).
- Task 1: complete (commits 202c1fb..7dba3fc, review clean).

## Task 2

- Commits `13a0cfdc..e12734af`: `1a274ca5` "repo enable: pin the digests before --local-only" (the pin test alone, on the code before the field), `e12734af` "repo enable: --local-only registers with publication off". Implementer `cycle-implementer` (Sonnet 5.5, high); status DONE_WITH_CONCERNS.
- Digest literals (intent and state) recorded in `1a274ca5` and unchanged after the field: the enable's ordinary digests are byte-stable (R-3).
- Tests red then green by exact name: `repo_enable_local_only` (every P4 row, PG13 among them, plus a re-enable of an off root with the flag that stays off), `enable_recorded_refuses_the_other_setting`, `enable_with_setup_refuses_an_off_registration`, the digest pin and a digest-change test, the `route_of` and `end_state_holds` tests, `a_preview_names_publication_only_when_it_sets_it`, one `cli` test of the flag's wiring. Unchanged and passing by exact name: both `mutation_confirmation` `invalid_remote` tests, `cli` `repository::enable_an_existing_repository` and the two `repo create` prepare tests, `cli` `human::repo_create_human_prepare_preview`, `mutation_contract`'s two preview golden tests, the `human_admin_tests` with a `RepositoryPreviewDto`. Golden rewritten: `cli_v1/help_root.json` (the one option, E-4). Static gates clean.
- Ruling 2-1: the stored setting is compared before the head and worktree checks, so an off root enabled without the flag on the wrong branch answers `invalid_input`, not `wrong_branch` — design Part A item 7 puts it "before any configuration or remote check"; the other setting is the bigger mistake — cost if wrong: a different code in a double-fault case.
- Ruling 2-2: with `--local-only`, an intended pull-request setup answers `invalid_input` before the remote's eligibility, so an explicit `pull_request` over an HTTPS remote answers `invalid_input`, not `invalid_remote` — the design's "before the configuration's own" — cost if wrong: same.
- `read/mod.rs` maps `PublicationSettingDiffers` to `internal_error` on the read side (unreachable from a read); `cargo fmt` reflowed a neighbouring `use` list in `tests/read_contract.rs`.
- Review (Sonnet): spec compliant, approved; no Critical or Important. Minor, carried to the final review: `REPO_ENABLE` repeats `MUTATION_INPUT`'s five options by hand (a comment should tie them); `require_publication_setting` reads outside the registration's write transaction (the lease and `ON CONFLICT DO NOTHING` close it, as its comment says); `end_state_holds` treats an off registration as not `repo create`'s end state (unreachable edge); blank lines around one new CLI test.
- Task 2: complete (commits 13a0cfd..e12734a, review clean).
