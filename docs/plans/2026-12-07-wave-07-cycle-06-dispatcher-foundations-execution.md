# Wave 07 Cycle 06 Execution Ledger: The Dispatcher's Foundations

Ticket: vh-eqzn3 (`01M91AM8JV71BNVYGNJHXTCAPR`), branch `manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`. Plan: document `01M999J972RWMFD8Y3J9GHES7D` (`docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-implementation.md`, on its own document branch), approved at revision 3 (`adb6e8b6`), its approval recorded in revision 4 (`1e063249`). Design: document `01M999J875TP4688RBGRS8NT7W` (revision 4, `b3d2790e`). Cycle document: `01M999J779MM7KKNHYNEGR7VHZ` (revision 4, `ed7cf7dc`).

Authority: the owner approved the documents, the two new result codes, the named test edits E-1 to E-12 and subagent-driven execution, and authorized implementation, on 2026-12-07 (Cycle document decisions 14 and 15). Implementers: Sonnet 5.5 at high effort. Design checkpoints (Tasks 3 and 7) and the final review: the most capable model. Any edit to an existing test other than E-1 to E-12 waits for the owner. Pushing beyond the ticket branch, closing, promoting and native CI each need the owner's word.

## Baseline

- Task 0, 2026-12-07: `origin/main` `42fd4ff0`, already merged into the branch (`56a9e0e9`); `git merge-base --is-ancestor origin/main HEAD` holds, so the merge is a no-op. HEAD `0d3bfc44` before this ledger, equal to `origin/manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`. Ticket status saved `in_progress` (`845cabd0`).
- Baseline `cargo check --all-features --locked`: clean, 58 s (cargo's time), 2026-12-07.

## Corrections

Task 0's re-check of design F-1 to F-25 at `845cabd0` (a read-only agent; no cargo): no cited path, name, signature or visibility is wrong. Corrections:

- C-1. F-1: `Transaction::new_unchecked` is at `src/factory/store.rs:360`, not `:359`.
- C-2. F-8: the public `open_at` is at `src/repository.rs:1745`; it delegates to `open_at_with_registry_observer` (`:5780`), whose `create_dir_all` is `:5783`. `RegisterSharedKeyRequest.public_key_path` is `Option<PathBuf>`.
- C-3. F-13: the poll's conflict check is `src/repository/remote/poll.rs:1937-1939`, its `ConflictPending` answer `:1944-1946`.
- C-4. F-22: `ssh_privacy::save` is `tests/support/ssh_privacy.rs:43` (`:19-41` is `load`); `SshRemoteFixture::start` is `tests/support/ssh_remote.rs:285`; `Pair::new` is `tests/remote_polling.rs:455`; `run_with_short_output_privacy` is defined at `tests/support/ssh_harness.rs:61`.
- C-5. F-16 omits `src/repository/mutation/outcome.rs`: an exhaustive `match` on `ResultCode` (arms at `:1010`, `:1035`, the completeness comment at `:1045`) fails to compile until Task 8 adds the two codes; `outcome_tests.rs`'s loops over `ResultCode::ALL` then cover them. Production code, in Task 8's scope.
- C-6. F-21 omits `CLI_TEXT_CASES` (`tests/support/cli.rs:466`) and `tests/cli.rs:107-120` (`fixture_directory_is_exactly_the_registered_cases`), which a new `.txt` golden must join: named edit E-11 (below).
- C-7. The named edits, confirmed by grep: E-1 to E-8 as the design gives them, with these limits. E-5's `CODES_NO_FIXTURE_CAN_PRODUCE` is a sized array (`[..; 4]`). E-8's `collaboration_exits.rs` count (53, 56) and `tests/cli/recovery_tables.rs`'s `verbs.len() == 15` change only if the API audit's C5 table changes, so Task 8 edits the audit's code lists and leaves its "C5 bindings and result-set key" table alone (ruling T0-1). E-9 matches nothing: no test asserts that `factory` has `approve` only, so E-9 is unused. E-10: `tests/read_contract.rs:1253` and `:1520` pin the `code` enums of `envelope.schema.json` and `request.schema.json` to `ResultCode::ALL`; Task 8 edits the two schemas and these tests need no edit. E-11: `CLI_TEXT_CASES` and `tests/cli.rs`'s fixture list, for each new `.txt` golden (Tasks 9 and 10). E-12: unused.
- C-8. `src/bin/manyhands-cli/startup_tests.rs` loops over the catalog: `every_available_run_starts_transport_before_service_and_maps_open_failure` (`:221`) holds every available `Kind::Read` verb (`factory stop`, `factory status`) to the transport-then-service start and exit 5 on an open failure, and `no_read_opens_the_terminal` (`:573`) keeps their terminal closed. Neither needs an edit; both bind Task 9's handlers.
- C-9. U-1 settled: a poll killed in the middle leaves its remote row active, and a new `poll once` with a new request ID answers `busy` (transient), not `recovery_required`, until the same request ID is sent again (which takes the row over) or a person runs `operation abandon` (`src/repository/remote/reservation.rs:1771-1786`, `:2130-2211`; `src/repository/mutation/bind/poll.rs:11-17`, `:737`; `src/repository/liveness.rs:1-17`: liveness never leads to a takeover). Design R-8 assumed `recovery_required`. Ruling T0-2, pending the owner's word.
- C-10. `--test remote_polling <name> -- --exact` with a name that matches no case runs nothing and exits 0 ("0 SSH cases passed"): Task 11 checks that the output says one case passed.
- C-11. The binary's test module for `dispatcher.rs` is mounted by `dispatcher.rs` itself (`#[cfg(test)] #[path = "dispatcher_tests.rs"] mod tests;`, as `approve.rs:395-397` does), so its tests run as `dispatcher::tests::<test>`.
- C-12. Cycle 04's store tests that open stores, for Task 2 Step 7 (`src/factory/store_tests.rs`): `a_changed_digest_waits_until_approved`, `one_version_per_file_and_a_revert_waits`, `absent_files_and_missing_stores`, `the_store_is_private_and_migrates_once`, `a_batch_of_approvals_is_one_transaction`, `approved_coverage_reads_each_approved_workflow_s_serves`, `a_row_whose_digest_is_not_its_content_s_is_corrupt`, `an_approval_expects_the_row_it_was_reviewed_against`, `an_approval_records_only_the_content_that_was_reviewed`, `approved_coverage_reads_odd_sources_and_refuses_corrupt_rows`, `the_store_says_whether_it_holds_a_digest`, `a_waiting_file_carries_the_row_it_was_read_against`.
- C-13. Task 10's `factory_setup` schema root needs a golden whose data validates without SSH: the answer of a setup that wrote the template (`invalid_configuration`) carries `SetupReport` data, so that golden carries the root.

## Pre-flight Scan

Pairs of tasks that share a file or an interface:

| Tasks | Shared | Producer against consumer | Found |
| --- | --- | --- | --- |
| 1, 4 | `src/factory/paths.rs` | Task 1 adds `is_format` and widens `is_hidden`; Task 4 adds `is_definition_hidden` over `is_format` | consistent |
| 1; 4, 6, 7, 9, 10 | `FactoryConfig` | Task 1 produces it; the others read it | consistent |
| 2, 3 | `next_sequence`, `seen_*` tables | `pub` in Task 2, first called in Task 3 | consistent |
| 2; 4, 6, 7 | the store's functions | Task 2 produces all of design Part B's table | consistent |
| 3; 6, 7 | `record_fetch` | Task 3 produces; setup's baseline and each poll call it | consistent |
| 3 | `src/factory/guard.rs` | Task 3 widens `judge`, `Judged` and `changes` (R-3) | consistent |
| 4, 7 | `serving`, `candidates`, `choose`, `StoreChoiceState` | Task 4 produces; Task 7's `survey` calls | consistent |
| 5; 6, 7 | `FactoryLock`, `lock_held`, `send_notice` | Task 5 produces | consistent |
| 6, 7 | `running(store, probe)` | Task 6's setup refuses "a dispatcher shown running by the store" (design Part F), but the plan has `running` produced by Task 7 | conflict: ruling P-1 |
| 6, 10 | `SetupSteps`, `setup` | Task 6 produces; Task 10's `TerminalSetup` implements the steps | consistent |
| 7; 9, 10 | `status`, `FactoryStatus`, `Dispatcher`, `ServicePolls`, `PromptGate`, `SystemProbe` re-export | Task 7 produces; the CLI consumes | consistent |
| 8, 9, 10 | result codes; schemas and their pins (E-2, E-5, E-6, E-7) | Task 8 the codes; Task 9 the stop and status schemas, `DATA` `&[]` for setup and run; Task 10 the setup schema | consistent |
| 9, 10 | `src/bin/manyhands-cli/dispatcher.rs` | Task 9 creates it with stop, status and placeholders for setup and run; Task 10 fills those | consistent |
| 9 | handler unit tests of a set-up factory's status | a test in the binary sees only the public library, and building a set-up factory needs the library's test fixtures | conflict: ruling P-2 |
| 6, 11 | `setup`, `Dispatcher::tick` from `tests/remote_polling.rs` | both `pub` and re-exported; Task 11 adds `factory` to the target's `pub use` | consistent |

Each task against itself:

| Task | Found |
| --- | --- |
| 0 | consistent |
| 1 | consistent: `is_format` has a production caller (`is_hidden`, used by `write_escaped`) |
| 2 | consistent |
| 3 | consistent: test-first with its design checkpoint at Step 5 |
| 4 | consistent: `is_definition_hidden` lands with its first production caller, `pause.rs` |
| 5 | consistent |
| 6 | needs `running` (P-1) |
| 7 | consistent: test-first with its design checkpoint at Step 10 |
| 8 | consistent |
| 9 | Step 2a's set-up-factory status row (P-2) |
| 10 | consistent |
| 11 | consistent |
| 12 | consistent |

## Owner Decisions In Execution

- Decision 16 (2026-12-07): a poll killed mid-way is recovered by the dispatcher itself: it records each poll's request ID before sending it and clears it when the poll answers, and at its start sends a recorded one again with the same ID (ruling T0-2). Lands in Task 7. To be recorded in the Cycle document's decisions, K-10 and the design's Part G at the next document revision.

- Decision 17 (2026-12-07): edit E-13 approved (`factory::store_tests::the_store_is_private_and_migrates_once`, `src/factory/store_tests.rs:307`, expects the migrations `["definition_approvals", "dispatcher"]`), and in advance any edit to an existing test that only adds this Cycle's new names (a migration, a verb, a code, a schema, a golden) to a list it pins, each logged here as E-n; any other kind of edit still stops for the owner.

## Rulings

- Ruling P-1: `pub fn running(store: &FactoryStore, probe: &dyn ProcessProbe) -> bool` lands in Task 6, in `src/factory/records.rs` beside `dispatcher_state`, with a row in `setup_tests::setup_refuses_while_a_dispatcher_runs`; Task 7's `status` and `factory run` call it from there. Why: setup needs it first (design Part F) and it reads only the store and a probe. Cost if wrong: a move between two files.
- Ruling T0-1: Task 8 adds the two codes to the API audit's lists of codes but not to its "C5 bindings and result-set key" table, so `tests/cli/recovery_tables.rs` (15 verbs) and `tests/cli/collaboration_exits.rs` (53 and 56) stay as they are. Why: the factory's verbs are not C5's request verbs, and Cycle 04 kept its verbs out the same way (`docs/RFC/cli-contract.md:1606`). Cost if wrong: the audit's C5 table does not list codes the CLI can now answer; the CLI contract's amendment paragraph names where they are pinned.
- Ruling T0-2, made the owner's decision 16 (2026-12-07, as recommended, over skipping the repository after repeated `busy` answers and telling the operator): the dispatcher records each poll's request ID in the store before sending it and clears it when the poll answers; at its start, before its first tick, it sends any recorded request ID again with the same input, which takes over the row a killed dispatcher left (Manyhands' own recovery, as the RFC's "Restart" asks). A `busy` that persists is an event, as any transient answer is. Why: C-9; without it, a dispatcher killed mid-poll leaves its repository answering `busy` at every later poll, with no notice. Cost if wrong: Task 7 gains a column and a step at start. Lands in Task 7.
- Ruling 1-1: `factory.toml` is parsed with `toml_edit::DocumentMut` rather than design Part A's `toml::Table`, since `toml` 0.8 here has no `preserve_order` and K-2 reports problems and agents in file order; `toml_edit` is already a dependency. Cost if wrong: none outside `config.rs`.
- Ruling 1-2: an I/O error opening or reading `factory.toml` (such as permission denied) is reported as `not_regular`, since the closed list has no I/O code. Cost if wrong: a misleading code for an unreadable file; the task review may ask for a new code.
- Ruling 3-1 (Task 3's design checkpoint, Opus, `task-3-checkpoint.md` in the SDD workspace): `seen_tips.ref` holds the full ref name; a change event's subject is N's full hex OID, not pinned by a row (`events_after` reads only the kind and the order); all commits are recorded before any ticket step, tickets are taken in ref-name order (sorted, as `read_published` does), each in one transaction with its tip, the other tips last; a ticket ref whose tip equals its last seen tip is skipped. Cost if wrong: none outside `observe.rs`.
- Ruling 3-2: a comment file is a blob whose mode passes `history::is_regular` (100644 or 100755), directly under `.manyhands/comments/<ID>/`, named `<ItemId>.md`; it "does not parse" when over `Bounds::DEFAULT.item_bytes`, not UTF-8, or not a comment by `parse_item` at its real path (so another item's comment, a ticket or a document); such a file is recorded as seen and records no event. A comment without `created_by` is conforming (`canonical::comment_author`) and is a person's. Symbolic links and nested files are not comments. Cost if wrong: a wake-up more or less for a malformed comment.
- Ruling 3-3: a ref under `refs/remotes/<remote>/` that names a tag object is skipped, never peeled (Part C lists refs that "name a commit"; the guard never peels). Cost if wrong: a tag pushed under a tracking ref is not recorded; `poll once` fetches no tags.
- Ruling 3-4: `ObserveError::Repository(String)` carries only `check_repository`'s problems; a judgement's problem records a change event (K-3). The bounds pass through the `pub(super)` seam (`record_fetch` passes `Bounds::DEFAULT`), with a fresh `Reader` per ticket. Cost if wrong: none outside `observe.rs`.
- Ruling 4-1: a worker's held ticket is taken only when it is still a candidate and is not flagged, parked or stuck; the exclusions of K-7 apply to it too, since `MH-DISPATCH-001` says a flagged, parked or stuck ticket is not taken. Cost if wrong: a held ticket Cycle 06b flags waits for `factory clear`, which is what a flag means.
- Ruling 4-2: a listed repository with no store record (never registered by setup) skips as `ci_unconfirmed`, the first of K-9's reasons it meets after the clone and registration checks. For Task 7: `StoreChoiceState::first_error()` keeps a store error the trait's plain answers cannot carry; the dispatcher reads it after `choose` and treats it as a store failure (R-20). Cost if wrong: a misnamed skip reason for an unregistered repository.
- Ruling 4-3: a repository whose governance is incomplete pauses every agent of `factory.toml` for it with `incomplete` when its state is `governed` or `none` (a repository in `conflict` or `unreadable` keeps that more specific reason), since the unreadable registration may be the source that governs it (Part D lists `complete == false` beside `conflict` and `unreadable`; Cycle 04's decision 9). Cost if wrong: a repository no source governs waits while another registration is unreadable, which Cycle 04's decision 9 accepts.
- Ruling 4-4: when the governing source is a listed repository skipped for its clone (`clone_missing`, `not_registered`, `clone_changed`), every agent pauses for the repositories it governs with `unreadable`, since its definitions cannot be trusted. Cost if wrong: a hub's repositories wait while the hub's clone is fixed.
- Ruling 4-5: the order of pause reasons follows Part D: `hub_pull_request` before `workflow_missing`. Cost if wrong: one reason shown instead of another.
- Ruling 5-1: the lock file's permissions are set to exactly 0444 on the open file after it is created, since the umask filters `mode(0o444)` and K-11 says "created read-only for everyone". Cost if wrong: none.
- Ruling 5-2: tests that run a real child keep the call count as the notice's limit but fail by a 60 s real-time deadline in the test's sleeper (nothing sleeps), and a test that re-runs itself in a child asserts the child ran exactly one test. Why: a loaded fast tier must not make them flaky or vacuous. Cost if wrong: none.
- Ruling P-2: Task 9 Step 2a's handler tests cover what the binary can build through the public library: the status of a directory with an invalid `factory.toml`, and the rendering of a `FactoryStatus` built by hand with a repository, a worker and a pause; the status of a set-up factory is proved by Task 7's `status_tests::status_of_a_factory`. Why: a binary's tests cannot reach the library's test fixtures, and a set-up factory needs a registered clone with an SSH remote. Cost if wrong: the handler's wiring of a set-up factory is covered only by the library and the SSH case.

## Tasks

- Task 5: complete (`851304b1..1099af62`). Implemented at `80b8c9d2`: `lock.rs` (no `unsafe`; `fs4`'s two "held" answers; `still_held` by device and inode) and `notice.rs`; seven tables red against stubs, then green. Task review (Opus): spec ✅, 0 Critical, 1 Important (two notice tests waited in real time), 7 Minor. Fix round 1 (`058340b4`): a yielding sleeper; ruling 5-1 (the lock file exactly 0444 whatever the umask, with a row that re-runs itself under `umask 077`). Fix round 2 (`1099af62`, ruling 5-2): a 60 s real-time failsafe in place of a call cap, and the umask child asserted to run one test. Both re-reviews: all addressed, no new breakage.
  - Deferred minors for the final review: the standard-input write is outside the limit (bounded by the value caps); the kill reaches only the direct child; a `try_wait` error reads as `Killed`; the refusal test accepts `NotRegular` or `Io` for all four paths; Unix-only test helpers warn on non-Unix builds; the environment test also ignores `OLDPWD`; reaping is not observable.
- Task 4: complete (`017458f3..58ec749a`). Implemented at `c9e7aebd`: `pause.rs`, `choose.rs`, `StoreChoiceState` (with `first_error()`, ruling 4-2), `paths::is_definition_hidden`; seven tables red against stubs, then green. Task review (Opus): spec ❌, 0 Critical, 1 Important (a held ticket taken while flagged, parked or stuck, against ruling 4-1), 5 Minor, and two open points the controller ruled (4-3, 4-4). Fix round 1 (`58ec749a`): the held ticket obeys the exclusions; incomplete governance pauses; a skipped hub pauses its repositories as `unreadable`; `hub_pull_request` before `workflow_missing` (4-5); eight rows red on the old code. Scoped re-review: all addressed; 4-3 read as keeping `conflict` and `unreadable` ahead of `incomplete`, which the controller confirms.
  - Deferred minors for the final review: an `expect` in `pause.rs:213`; the `person_commented_since` store row cannot fail on a missing condition check; `first_error`'s doc overstates (Task 7 must discard a pass with a store error, R-20); `skip_reason` compares the text `recovery_required` rather than `ResultCode::RecoveryRequired.as_str()`; `serving`'s doc comment is stale after the fix; the three held-ticket rows differ only in label. In production, ruling 4-4 applies only to a `clone_changed` hub (a missing hub's clone makes governance incomplete first; an unregistered one governs nothing).
- Task 3: complete (`359af396..77e1186d`). Test-first: phase 1 (`2241099b`) wrote three tables, 39 rows, all red against a stub; the design checkpoint (Opus) changed four rows, added four (a tip-write failure rolling back a ticket's events, a second URL recording everything again, a comment added and removed between fetches, a bound reached), dropped one and settled ten questions (rulings 3-1 to 3-4); phase 2 (`77e1186d`) ran the new rows red, then implemented Part C (`record_fetch_with(.., batch, bounds)` behind `record_fetch`; `judge`, `Judged` and `changes` made `pub(crate)`), with a mutation check (O taken as B) failing the "change undone" row. Task review (Opus): spec ✅, 0 Critical, 0 Important, 8 Minor.
  - Deferred minors for the final review: a missing comment blob recorded as seen with no event (a damaged clone loses that wake-up), while a missing comment folder records a change; non-UTF-8 ref names read lossily can collide (fails safe); each ticket's write transaction stays open during the judgement (a large branch can hold `factory stop` past the 5 s busy timeout); statements prepared per commit (`prepare_cached`); comment files read without an overall bound; `begin` repeats `FactoryStore::write_transaction` and `FOLDER` repeats `history.rs`'s; no row covers the comment-problem or missing-primary branches; commit `2241099b` is red by design (no bisect point). For Task 7: a ref whose object is missing from the clone fails every recording, an `error` event each tick.
- Task 2: complete (`acfbab43..0b73a0c2`). Implemented at `2e57a9e5` (DONE_WITH_CONCERNS): one pre-existing test red, `store_tests::the_store_is_private_and_migrates_once`, which the owner's decision 17 approved editing as E-13 (`0ab919a2`). Choices where Part B is silent: `take_stop_requests` marks a request taken with `taken_at = requested_at` (the store reads no clock); `told_all` and `polls` return tuples; `begin_run` takes its `began_sequence` from `next_sequence`; writers needing a missing row answer `Corrupt`. Task review (Opus): spec ✅ (one Extra, a public `EventKind`), 0 Critical, 1 Important (that `EventKind` collides with Part G's), 6 Minor. Fix round 1 (`0b73a0c2`): `TicketEventKind`; ruling 2-1 (K-4: a corrupt stored time answers `Corrupt`, never a panic: `checked_to_offset` in `stamp` and `unstamp`, with a row red on the old code); ruling 2-2 (Part B's time rule: `worker_since` is an `Option<OffsetDateTime>`). Scoped re-review: all addressed, no new breakage.
  - Deferred minors for the final review: refusals of a caller's input labelled `Corrupt`; `taken_at = requested_at` as a marker (Cycle 06b may add `at_nanos`); two test rows prove less than they appear (integer comparison, the `i128::MIN` clamp); commit `2e57a9e5` is red until `0ab919a2` (no bisect point there); red evidence per test, with the empty-answer rows green against the stub; no assertion pins the stored text of `ticket_state.worker_since` (the re-review).
- Task 1: complete (`65dab3a1..b73ba5a4`). Implemented at `6ff1cf98` (DONE_WITH_CONCERNS: rulings 1-1 and 1-2; `repository = []` is `empty_list` and `repository = [1]` is `wrong_type`). Task review (Opus): spec ❌, 0 Critical, 1 Important (a duplicate repository name or URL went unreported when the earlier repository had another problem), 6 Minor (deferred, below). Fix round 1 (`b73ba5a4`, two rows red on the old code): the scoped re-review found it addressed, with no new breakage.
  - Deferred minors for the final review: `not_regular` names I/O failures too (ruling 1-2); an `unreachable!` in `parse_factory_config` (`config.rs:309`); `notify = ["", 1]` reports only the wrong type; a mid-table `expect` in `reading_the_file`; the uncommented template asserted only as non-empty; no row isolates a repository's missing `url`.
- Task 0: complete (no code; the ledger and the pre-flight scan; C-1 to C-13; rulings P-1, P-2, T0-1 and T0-2; T0-2 became the owner's decision 16).

## Red Runs

- Task 3: phase 1 (`2241099b`) 12, 11 and 16 rows red against the stub; after the checkpoint, 14, 11 and 17 rows red; green at `77e1186d` with `guard_tests::the_agents_changes`.

- Task 2 (`2e57a9e5`): the four `records_tests` red against stubs (first failing assertion per test), then green; Cycle 04's twelve store tests green after E-13; the round-1 fix's corrupt-time rows red on the old `unstamp` (a panic).

- Task 1 (`6ff1cf98`): `config_tests::{the_settings_parse, every_problem_is_reported, worker_names, reading_the_file}` and `paths_tests::format_and_hidden_characters` each red against a stub, then green with Cycle 05's `paths_tests::folds_and_special_folds`; static gates clean (the implementer's report). Two tables stopped at their first failing assertion in the red run; their other rows are red by construction (the stub answers a value no row expects).

## Gate Runs

## Review And Closure
