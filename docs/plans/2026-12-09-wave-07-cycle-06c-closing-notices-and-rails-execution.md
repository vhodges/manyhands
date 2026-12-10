# Wave 07 Cycle 06c Execution Ledger: Closing, Notices, Rails And Operating Commands

Ticket: vh-0z35y (`01M9BTJTH2JDEB6X5H54W11P45`), branch `manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. Plan: `01M9EESR9XYFW1A0HMA9MP23J8` (`docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-implementation.md`, approved at `57751ffe`). Design: `01M9EESQ6H3GSYV4ZNS4WB0FCH` (`701ee654`). Cycle document: `01M9EESP3AJB4BPG6EDZWS4T8D` (`62851fb6`).

Authority: the Cycle document's decisions 1 to 9 (decision 8, the approval of revision 4, the consent change of design R-5 and the named edits E-1 to E-16; decision 9, the authorization, both 2026-12-09). Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the design checkpoints of Tasks 1, 2, 7 and 10 and for the final review. The peer session `manyhands-99` (Cycle 07) is told before each cargo command.

## Baseline

- Task 0, 2026-12-09: `git fetch origin`, `git merge origin/main` in the ticket worktree: already up to date (planning's comments had merged main). origin/main `c21a5394`; ticket HEAD `1892ef4b`, then `e99440bc` after the status save. Never rebased.
- Ticket status `in_progress` saved and published (`e99440bc`).
- Baseline `devenv shell -- cargo check --all-features --locked` at `e99440bc`: passed, 64 s.

## Corrections

(Task 0's re-check of the design's F-1 to F-23 and E-1 to E-16 at `e99440bc`, by a read-only agent; none changes a decision or ruling.)

- C-1: F-1 and R-1 count 25 `CloseTicketRequest` literals; HEAD has 18 literals, 6 return types and 1 destructure. R-1 stands.
- C-2: F-23's context child error return is `promotion/run.rs:869-871`, not `:874-876`.
- C-3: F-23's abandon of a gone context is `promotion/run.rs:861-868`.
- C-4: F-3's `primary_advanced` is `closure/checkpoint.rs:819-826` (the answer at `:824`).
- C-5: F-5's fetch is `remote/sync.rs:8996-9003`, its advertisement `:9004-9010`; `:9011-9030` compares them with the tracking refs.
- C-6: E-1 adds the exact migration-name lists a fourth migration breaks: `records_tests.rs:157-160` and `:1741-1745` (`"definition_approvals,dispatcher,rails,runs"`) and `store_tests.rs:305`; `TABLES`' count 17 changes with it.
- C-7: `RunEnv.workflows` is `run.rs:162`.
- C-8: `let_go`'s closed-ticket release is `run/after.rs:713-716`.
- C-9: `RUNS_SQL` is `store.rs:599`; `migrate` `:632-643` (IMMEDIATE at `:638`).
- C-10: `deliver`'s `send_notice` call is `dispatcher.rs:1949-1955`.
- C-11: the guard's window check is `guard.rs:760` (`check_new_commits` at `:702`, the window read at `:709-710`).
- C-12: `ConfigProblemCode::ALL` is `config.rs:140`.
- C-13: the parser's own `FactoryConfig` literal (`config.rs:302`) changes in Task 4 too (production, not E-2); so do `ChoiceInput` (`dispatcher.rs:352`, Task 8) and `FactoryStatus` (`status.rs:109`, Task 11).
- C-14: the `factory status` doc text is `src/bin/manyhands-cli/dispatcher.rs:979-980`; `factory_stop` is `:711`.
- C-15: `show_item` is `read/items.rs:2881`.
- C-16: `PromotionIo::synchronize` is `promotion/run.rs:23-30`; `synchronize_promotion_child_observed` ends `:6391`.

**E-9's sites** (no test matches the eight enums exhaustively; these pin lists):

1. `records_tests.rs:1058` (`runs_steps_ends_and_outcomes`) iterates `RunStep::ALL`: no edit; it exercises the new CHECK once `Acting` and `Clearing` are in `ALL`.
2. `records_tests.rs:1067-1082` (same test) pairs five `RunEnded` values with `RunOutcome::ALL[n]`: `Cleared` is appended last to `RunOutcome::ALL`; the new ends get rows of their own in Task 3's new test, not in this array (named edit only if Task 3 must touch it, logged).
3. `dispatcher_tests.rs:2630` `samples()` and 4. `:3338-3350` (the `StopReason` table), in `events_change_only_when_state_changes`: not compile-checked; Task 12's new test `each_event_reads_as_designed` covers the new events and stop reasons, so these stay unedited.
5. `src/bin/manyhands-cli/catalog_tests.rs:182` (`catalog_repository_rules_and_planned_metadata_match_the_design`): Task 9 adds `"clear"` to the factory verbs that refuse `--repo`.
6. `tests/support/cli.rs:236` `CLI_CASES` (pinned by `tests/cli.rs:108`): Task 9 adds `factory_clear` for its golden.

**E-10's sites:** none to edit. The six Cycle 06b sites that count a flag's or park's notices (`run_tests.rs:2407, 3354, 6035, 8184`; `restart_tests.rs:536, 592`) all resolve to the operator, since no fixture's queue has an owner and no test ticket an assignee; they stay green unchanged as controls.

**Test addressing** for exact-name filters: lib `factory::<module>_tests::<test>`; `repository::closure::run_tests::`, `repository::closure::checkpoint::tests::`, `repository::closure::observe::tests::`; a new `tips_tests.rs` attaches as `repository::closure::tips_tests::`; a new `factory_close_tests.rs` in `bind/mod.rs` as `repository::mutation::bind::factory_close_tests::`; `--test cli factory::<test>`; `--bin manyhands-cli dispatcher::tests::<test>` and `catalog::tests::<test>`. Most `run_tests` and `restart_tests` cases are rows of one table `#[test]`: a row is run through its table's test name.


## Pre-flight Scan

| Tasks | Shared file or interface | Produces / consumes | Finding |
| --- | --- | --- | --- |
| 1, 2 | `close_ticket_expecting`, `ClosureTips` | 1 produces `pub(in crate::repository)`; 2 calls it from `mutation/progress.rs`, inside `crate::repository` | consistent |
| 2, 7 | `Publisher::close -> CloseAnswer { code, unfinished }`; `Wire` (`run_tests.rs`) | 2 adds the method and `Wire`'s forwarding; 7's table injects `merge_required` "through `Wire`" | 2 gives `Wire` forwarding only; 7 needs scripted close answers. Ruling P-1. |
| 3, 6, 7, 10 | `RunStep::{Acting, Clearing}`, `OwedKind::Close` arms in `run.rs` | 3 adds arms that leave the run where it is; 6, 7 and 10 fill them | consistent |
| 3, 4 | `RunEnded::{TimedOut, Stopped, RateLimited}` (3), `RunEnd::RateLimited` (4) | each adds arms in every exhaustive match of its enum | consistent |
| 3, 8 | `worker_backoffs`, `StepChange.backoff`, `backoffs(now)` | 3 records; 8 writes and reads | consistent |
| 3, 9 | `ClearListing`, `request_clear` (store) | 3 produces; 9 consumes | consistent |
| 3, 5, 7, 10, 13 | `StepChange.notices`, `owed_notices`, `notice_told`, `notice_attempted`, `notice_order` | 3 records; 5 tells; 7 and 10 owe notices; 13 adds `record:` | consistent |
| 4, 8 | `WorkerRun::end`, `RunEnd::RateLimited`, `PatientRun`, `TestHost::rate_limited` | 4 produces; 8 consumes | consistent |
| 5, 7, 8, 10, 12 | `dispatcher.rs` (`tell`, events), `dispatcher_tests.rs` (`brief_one`, E-11) | each event task adds `brief_one`'s arm in its own commit | consistent |
| 6, 7 | `run/act.rs`, `act_tests.rs` | 6 leaves the `close` arm at `acting`; 7 fills it | consistent |
| 7, 14 | the `BeforeCloseSent` hook (`run.rs`) | Task 7's Files add it; the File Map's Task 14 row also names it | Ruling P-2. |
| 8, 10 | `choose.rs` (8: backoff; 10: runs of kind `clear` hold no worker), `records.rs` (`worker_has_unended_run`) | sequential edits of one file | consistent |
| 8, 10 | the stuck mark | 8 writes it; 10 clears it | consistent |
| 9, 10 | the clear request and its listing | 9 writes; 10 takes | consistent |
| 9, 11 | `src/bin/manyhands-cli/dispatcher.rs`, `dispatcher_tests.rs` | 9 adds `factory clear`'s handler; 11 the status members, `--id` and `--watch` | sequential edits |
| 9, 12, 16 | `docs/RFC/cli-contract.md` | 9 writes the taxonomy entry and `factory clear`'s row; 12 rewrites the `run`, `stop` and `status` rows; 16 writes the dated amendment recording them | consistent |
| 11, 12 | `--watch`/`--id` refusal (`dispatcher.rs:997`) and its help summaries (`catalog.rs:143, 149`) | 11 removes the refusal and its tests (E-4); 12 rewrites the help texts | Ruling P-3. |
| 13, 15 | `factory setup`'s host step | 13 changes it; 15's SSH case calls `setup` | consistent: 15 runs after 13 |
| 14, 15 | everything before them | consume only | consistent |

Each task's own text: Task 1's row "a session whose key cannot be used before the checkpoint" needs a seam session that can withhold its key, which `RemoteWorld`'s `NoPassphrase` provider does not offer as written; Task 1's design checkpoint decides how (U-6). Task 9's and Task 11's undeterminable-directory cases are in-process (revision 4); their files agree. Every other task's tests and files agree with each other.

## Owner Decisions In Execution

- 2026-12-10, Task 8: the owner approved two edits of existing Cycle 06b test rows that decision 5's start-failure backoff changes, as named edits E-17 (`run_tests::before_a_run`, row "a host that fails to start": expects 2 runs after two ticks, the second failure having put the worker in backoff) and E-18 (`run_tests::letting_go`, row `a_later_run_is_told` (a): the skewed clock steps past the 30-minute backoff between its two ticks, so the row still proves the forgotten `run:` wait is told again).

## Rulings

- P-1: Task 7 may extend `Wire` (test support in `run_tests.rs`) with scripted close answers for the rows that inject a code — E-14 names `Wire`'s `close`; scripting it is part of that edit — cost if wrong: a test-support change outside E-14's words, visible in Task 7's diff.
- P-2: Task 7 adds the `BeforeCloseSent` hook (its Files list); Task 14 only uses it — the hook belongs with the step it interrupts — cost if wrong: none, one task or the other.
- T0-1: E-9's sites 5 and 6 are named edits of Task 9; sites 1 to 4 need no edit (the new rows go in new tests) — E-9 is the approved class for this Cycle's names in pinned lists — cost if wrong: a pinned list caught at the task's own test run.
- T0-2: E-10 has no site to edit; the person-recipient behavior is tested by Tasks 5 to 7 and 14 — cost if wrong: none.
- 1-1 (Task 1 checkpoint, B-1): with tips, the close's context synchronization refuses any update of the clone's ticket branch, a fast-forward included, before recording or pushing it, and answers `external_change`; carried by a private argument of `synchronize_remote_observed_inner`, not a new `SynchronizationSettings` field (whose const is pinned in `tests/mutation_remote.rs:421`) — a fast-forward to a person's closure would otherwise integrate and push what the approval check never saw, against K-1 — cost if wrong: a close whose published ticket branch only gained the dispatcher's own commits is refused and handed back.
- 1-2 (B-2): a stop after the checkpoint that is not transient ends the parent's reservation row as `end_parent_row` does (`lifecycle_record.rs:571`, with an `interrupted` sibling) in `finish_steps`, so no reservation stays held (K-1); a test sends the stopped close again through `close_ticket` and it finishes — `acknowledge` keeps a close's row reserved (`reservation.rs:748-762`) — cost if wrong: a later continuation must re-take the row, which `restart_remote_lifecycle` does.
- 1-3 (I-1): `synchronize_promotion_child_observed` keeps its signature; a sibling takes the settings, so its five test callers do not change — cost if wrong: two near-identical entry points.
- 1-4 (I-2): the tips ride on `IntegrationRequest` and are checked in `prepare_integration_for`, not on `LeasedIntegration` (four test literals); after the checkpoint a mismatch answers `recovery_required`, since `external_change` there abandons a written checkpoint (`run.rs:949`) — cost if wrong: none found.
- 1-5 (I-3): a row moves only the tracking primary at `Recording` (K-1's row 4, the published-primary half) — cost if wrong: none.
- 1-6 (I-4): "transient" is decided by the code the binding answers (K-1's list), pinned by a table-driven unit test that also covers the codes the seam cannot produce; `remote_unavailable` is not transient, and `KeySourceChanged` (which answers `external_change`) is not a key stop; one row stops transiently after the checkpoint and is then continued to a close — cost if wrong: a code classed wrongly is caught by the unit table.
- 1-7 (C-2): a replay of the same operation after a stop before the checkpoint may answer `external_change` (the abandoned record keeps a refusal); the factory's request replays its own stored answer (Task 2) — cost if wrong: the library's replay code differs from its first answer, which the dispatcher never sees.
- 1-8 (Task 1 report, M-10): no row for the published primary without a publication remote — every factory clone has one, and the seam's world always does — cost if wrong: that branch of Part A's consent check is covered by reading only.
- 1-9 (Task 1 notes the checkpoint review asked for): M-5, a primary child that stops for anything not transient is let go with `let_go`; a `false` answer (a retained child, such as `identity_required`, which `refuse_divergence` should make unreachable) would leave its row held, and Task 1's code ignores it (task review Minor 1, deferred). M-6, a cleanup's own reservation answering `busy` or `poll_yielding` reads as `recovery_required` and so as a stop, not a transient one; the factory's clone is private to the dispatcher, so it is unlikely; recorded here, a Known Limit if the final review finds it reachable. M-12, a primary child that refuses after verifying its own earlier push stores `recovery_required` while the closure is on the remote; K-13's reading by state (closed by this close, unfinished) handles it in Task 7.
- 2-1 (Task 2 checkpoint, concern 1): the tips binding's preview checks run in `prepare`, in the order observe, configuration and identity, `held`, blocked, context; a refusal there writes nothing and leaves no request accepted — K-2's "writing nothing" for a blocked preview and a preview that is not T — cost if wrong: a departure from Part B's "in `call()`", within K-2.
- 2-2 (U-7, concerns 2 and 3): for the tips binding every answer whose code is not in K-1's transient list (`transient_code`) is final, `discovery_pending` included, so the request finishes; transient codes stay owed — an accepted `ticket close` record would otherwise hold setup changes (`setup/change.rs:451-520`) and the operator's `operation resume` would answer `original_request_required` — cost if wrong: a `discovery_pending` close is not resent, which K-13 already treats as closed.
- 2-3 (I-1): a context stop before the checkpoint that the library ended answers the stop's code and data, not `external_change`; a new row pins `remote_branch_deleted` (a person deleted the published branch: `{remote_branch_deleted, unfinished false}`, the request finished, a resend replaying the same code) — K-1's row 5 and K-13's hand-back reason need the code — cost if wrong: none found.
- 2-4 (concern 4): `CloseAnswer.unfinished` is the registry's state for the ticket's closure after the answer, a blocked-by-operation preview included — cost if wrong: none.
- 2-5 (I-2): the factory's binding wraps `LifecycleBinding<Close>` in a child module of `bind/lifecycle.rs`, sharing a private call path, instead of a `tips` field on `LifecycleBinding`, so the nine `LifecycleBinding` literals in `bind/lifecycle_tests.rs` do not change (no E-17) and `ticket close`'s paths stay as they are — cost if wrong: the design's Part B names a field; the wrapper is its structure, not its contract.
- 2-6 (concerns 5 and 6): the post-checkpoint rows reach their state by cancelling a first send at `integrating` and resending under the same request ID; the `operation resume` row asserts `ok` — cost if wrong: none.
- 3-1 (Task 3 report): `take_clear_requests` marks every request it reads taken, while K-10's first row leaves a request waiting untaken; Task 10 adds a read that does not mark, or takes only the requests it starts, and its design checkpoint decides — the store's call signatures were fixed by the plan — cost if wrong: a waiting request reads as taken in `factory status` until Task 10.
- 3-2: `last_run` (Cycle 06b's baseline for `changed_since`) still reads its own end list, without `timed_out`, `stopped` and `rate_limited`; Task 8 decides whether those count as runs that reached the host for it — cost if wrong: an agent's `changed_since` baseline skips such a run.
- 3-3: `counts().last_result` is the latest counted run's outcome, or its end when it has none, as K-11 pairs it with the counted runs; Task 11 uses it as built — cost if wrong: a ticket whose last run was not counted shows an older result.
- 5-1 (Task 5 report): a notice owed for a repository `factory.toml` no longer lists is told to the operator alone, with an empty repository name, since no approved workflow or published file can name its person — cost if wrong: such a ticket's person is not told.
- 5-2: `untell_all`, and `untell` for the operator's row, also clear the subject's `notice_attempts`, so a forgotten subject raised again orders as never attempted (Task 3 review Minor 3) — cost if wrong: none.
- 6-1 (Task 6 report): a ticket the `notify` action let go that still matches its agent's `take` is chosen again by the choice, in the same tick or the next; K-6's letting go is done, and a workflow whose agent takes the status it notifies on runs again until the rails make the ticket stuck (K-8) — the choice is Cycle 06's and the rails bound the loop — cost if wrong: a misconfigured workflow spends runs and notices before it is stuck.
- 6-2: `RunEnv.workflows` is the survey's governing workflow, valid and read with the tick's definitions (Cycle 06b's guard uses the same map); Task 6's `workflow_missing` row publishes an unparseable workflow to reach it — cost if wrong: none for this task.
- 7-1 (Task 7 checkpoint, B-1): after a close answer, the poll stops the close's handling only for a store failure or a key code; otherwise K-13 is applied from the close's own answer and the state, so a transient close is paid nothing and told once under `run:`; a row has the poll answer `busy` — the library expects that poll to answer `busy` after a transient stop — cost if wrong: none found.
- 7-2 (I-1): rows that count transient tellings read the notice log or the events, not `told_runs` (one row per subject and recipient, forgotten by `release_hold`).
- 7-3 (I-2, I-3, I-4): row 5 measures ticks 2 and 3; row 6's conflict is an overlapping edit (`status`) after the run's publication; row 4 moves the primary at K-5's step-1 poll and asserts one `ok` request.
- 7-4 (I-5): a key-code close answer sets `StopReason::Key` itself, not through the poll.
- 7-5 (I-6): the action's workflow is read with `get`; a workflow missing at a later tick waits under `workflow_missing`; a restart row pins it.
- 7-6 (concern 1): the paid mark, the result, the step and the owed notices are written in one transaction through a new `StepChange.paid` field in `records.rs` (outside Task 7's Files list, logged here) — Part F requires one transaction, and two would misread a restart — cost if wrong: a small records change in Task 7's commit.
- 7-7 (concern 2): `transient_code` is widened to `pub(crate)` and re-exported for the factory, not copied — one source for K-1's list; `promotion/run.rs` already selects the `document_promotion` SSH target — cost if wrong: none.
- 7-8 (concerns 3 to 5): `reconfirmation_required` is never answered as a code (the binding maps it to `external_change`), so no row of its own; `closed_elsewhere` prints no event (K-15 lists none); a transient wait is told once per distinct code (K-7's "once per reason") — cost if wrong: none.
- 7-9 (concerns 6 and 7): the first transient `cancelled` is marked on the owed row (`store.stopped`) so "cancelled twice" survives a restart; `BeforeCloseSent` is `WireHandle::before_close` (and the existing crash point `Where::BeforeCall(Acting, Close)`), with no new `Where` variant; Task 14 uses them — cost if wrong: none.
- 7-10 (concerns 8 and 9): rows 2 and 3 are folded now, 12/13 and 20/21 only with a unit test of K-13's choice; row 14 may accept either refusal code; any other row edit in phase 2 is reported to the controller first.
- 7-11 (Task 7 review m-1): a close that answered `ok`, `already_applied` or `discovery_pending` while the published primary does not show the closure (`Judged::Unseen`) stays owed and is sent again; the final review's fix wave makes it tell once under `run:` with the code (Global Constraints: every wait is told) — probably unreachable, since those answers come after a remote outcome — cost if wrong: a silent resend until the fix wave.
- 7-12 (m-2): a key code on a closure this close made stops the dispatcher, where K-13's row 2 would owe and resend it — the next poll stops on the key code anyway — cost if wrong: none.
- 7-13 (m-3): the close action does not call `preview_ticket_closure`; an already-closed ticket is read from the ticket's files (as `let_go`'s `is_closed` does), and the factory's close previews in its own `prepare` (Task 2) — a departure from Part F's wording, within K-5 — cost if wrong: none found.
- 7-14 (review ⚠): after a close stops past its checkpoint, the next poll may answer `recovery_required` while the closure operation is unfinished, so `let_go` (which polls first) may wait, holding the ticket, until the operator recovers it; Tasks 14 and 15 observe it with a real stop, and Task 17 records it as a Known Limit if it holds — cost if wrong: a Known Limit missing.
- 7-15 (m-8): `primary_moving` is told whenever the tick's sendings are spent with the branch not settled, which also covers a peer pushing the ticket's branch at every sending — the wait is bounded and told — cost if wrong: a less precise reason.
- P-3: Task 11 removes the `--watch` and `--id` refusals and their tests (E-4) and makes them work; Task 12 rewrites every remaining text that names Cycle 06b, the help summaries for `--watch` and `--id` included — the File Map gives the texts to Task 12 — cost if wrong: for one task the help says `--watch` arrives with Cycle 06b while it works.

## Dead Code

(Items marked `#[cfg_attr(not(test), expect(dead_code))]` until a later task uses them, with the task that removes the mark.)

- `close_ticket_expecting` (`src/repository/closure/mod.rs`): Task 2 removes the mark when `factory_ticket_close` calls it (checkpoint M-7). Removed in Task 2 (`c5b25603`).
- `END_GRACE` (`src/factory/dispatcher.rs`): `#[expect(dead_code)]` (clippy also flags it in the test build); Task 8 removes it.
- `HostKind::PatientRun` and `HostKind::RateLimited` (`src/factory/run_tests.rs`): `#[allow(dead_code)]`, since `expect` is unfulfilled in the integration-test builds that include `run_tests.rs` by path; Task 8 removes both.

## Tasks

- Task 0: complete (`e99440bc`..`8750dbd0`; comment `f623ea5a`).
- Task 1: complete (`f623ea5a`..`1c230d5e`). Phase 1: the table `a_close_with_tips` red and the checkpoint questions answered (U-1: the seam serves the close's guarded removal, so no transport change and the narrower SSH tier stands; U-5: the primary child's refusal answers `recovery_required`; U-6: the runner places per row). Design checkpoint (most capable model): proceed with changes, 2 Blocking, 4 Important, 12 Minor, ruled as 1-1 to 1-9. Phase 2 (`2a0fce80`): Part A, 17 rows and a classification unit test, the five existing closure tests by exact name, the static gates. Task review: one Important (the post-checkpoint tips check outside the lease); fix round 1 (`1c230d5e`) moved it under the lease and pinned the poll row to `recovery_required`; re-review clean. Deferred Minors, for the final review: ignored failures of `interrupt_parent_row`'s transaction and `let_go` (`promotion/run.rs`), the classifier test's completeness, the classifier's missing red run, the new table also running in six SSH-harness targets that compile the library by path (about 3 minutes; Task 17's timings), and polish.

- Task 2: complete (`83b69812`..`c5b25603`). Phase 1: the table `the_factory_close` red and U-7 answered (yes: a final answer finishes the request while the operation stays unfinished). Design checkpoint (most capable model): proceed with changes, 0 Blocking, 2 Important, 11 Minor, ruled as 2-1 to 2-6 (the preview checks in `prepare`; non-transient answers final; a context stop keeps its own code; `unfinished` from the registry; a wrapper binding `FactoryClose` in `bind/lifecycle_factory.rs` instead of a field, so `lifecycle_tests.rs` is untouched; cancel-and-resend for the post-checkpoint rows). Phase 2 (`c5b25603`): 16 rows green, the stopped and consent tests and two `tests/cli/lifecycle.rs` tests by exact name, the static gates. Task review (most capable model): approved, 9 Minor deferred to the final review (recovery offers cleared too widely; an undocumented corner where a re-entry with no parent and `remote_unavailable` finishes; re-entry deleting the request on an `observe` failure; row 11's resume assertion; a comment; duplicated test helpers and checks; doc polish).
- Task 3: complete (`93b38189`..`0b4a20a2`). The `rails` migration (six new tables; `run_progress`, `run_owed` and `notices_told` rebuilt) and Part C's records; 16 tests green after a red run (12 new, E-1's three, `runs_steps_ends_and_outcomes` unedited); the static gates; no dead-code mark needed. Rulings 3-1 to 3-3. Task review (most capable model): approved; 6 Minor deferred, three of them notes for later tasks (an owed notice keeps its first reason, Tasks 5 to 7; `notice_attempts` never pruned, Task 5; `find_ticket` also finds a ticket by its comments, Task 9; a direct check of the end-to-reached mapping, Task 8).
- Task 4: complete (`62f8e3d1`..`257643f7`). The three rails keys through one bounded reader, `WorkerRun::end` (required) on every implementation, `RunEnd::RateLimited` (recorded as an exit until Task 8), `TestHost::rate_limited`, the `PatientRun` host kind, `END_GRACE`; four new tests red then green; E-2 (two literals; the helpers parse text and needed none), E-3, E-15; the static gates. Task review: approved, 5 Minor deferred (two notes for Task 8: `PatientHost` drops a failing `ScriptedRun`'s end, and the interim `RateLimited` arm).
- Task 5: complete (`28856d26`..`2bd751b2`). Notices to people: `recipients::person`, audiences resolved at telling, per-recipient told-once with the owed row finished in the telling's transaction, one order with a 60 s budget by the commands' waits, checks between notices (a stop keeps its kind, a Ctrl-C only if new), `tick_with`, the injected sender; 7 new tests red then green, the six E-10 controls and five existing notice tests green; rulings 5-1, 5-2. Task review (most capable model): approved, 8 Minor deferred; the final review should weigh Minor 2 (with no survey in a tick, the operator's notices wait for the next tick too, where Cycle 06b told the operator regardless) and Minor 6 (two `notice` events with no recipient for a flag told to a person and the operator).
- Task 6: complete (`8889a300`..`967225f3`). `finish_published` reads the status at the published tip and the tick's workflow; `acting` with the action in the same step; `notify` owes the person's notice and lets go in one transaction; `let_go` lets go always after `notified`, `handed_back` or `close_stopped`; `workflow_missing` waits at `published`. Table `act_tests::actions_after_a_run` red then green (two controls), `implement_refuse_and_park` green; rulings 6-1, 6-2. Task review: approved, 6 Minor deferred (the final review should weigh Minor 3: an absent or unparsable branch file falls back to the primary's status, and neither parsing decides "no action" for good).
- Task 7: complete (`919ef3d2`..`c0811878`). The close action (K-5 steps 1 to 4), `send_close` with K-13's pure `judge` (state, then `unfinished`, then code), `pay_owed`'s close pass, `StepChange.paid` (7-6), `transient_code` widened (7-7), the events `closed`, `handed_back`, `close_stopped` with `brief_one`'s arms, `handback:` and `close:` notices; the table (29 rows, 146 s), Task 6's table, `implement_refuse_and_park`, the classifier and the new unit tests by exact name; the static gates. Design checkpoint: 1 Blocking, 6 Important, ruled 7-1 to 7-10. Task review (most capable model): approved; rulings 7-11 to 7-15; 8 Minor deferred, one (7-11, the silent `Unseen` resend) for the fix wave.

## Red Runs

- Task 1, `repository::closure::tips_tests::a_close_with_tips`: phase 1, 15 rows, 14 red against a `todo!()` stub, the control green; phase 2, 17 rows, 16 red, the control green; then green. Three rows ("nothing moved", "cancelled before the checkpoint", "a key that cannot be used") were green on a stub that delegated to `close_ticket_observed`: they pin behavior that stays as it is, and are red only through `todo!()` (checkpoint M-8). `transient_stops_are_those_whose_code_is_k1s_list` had no red run (task review Minor 3); it is a classification table that a constant stub would fail.
- Task 2, `repository::mutation::bind::factory_close_tests::the_factory_close`: phase 1, 13 rows, 12 red at `todo!()` stubs, the control green; phase 2, 16 rows, 15 red, the control green; then green (25.7 s).
- Task 7, `factory::act_tests::the_close_action`: phase 1, 29 rows, all red against an empty `close` arm (85 s); phase 2, the changed table (rows 2 and 3 folded; 13 and 21 folded into K-13 unit tests `factory::run::act::judge_tests`; rows 4, 5, 6, 17, 22 reworked per 7-2 and 7-3; three new rows) red again with the arm emptied, then green (146 s). Test-support edits under P-1/E-14: `Wire`'s `answer_close`, `before_close`, `answer_sync(nth, code)`, `closes`, `order` and `Sent::Close`, and the `sends()` helper's `Close` arm.
- Task 3: 16 tests red against stubs, then green; the `counts_follow_the_rules` rows that expect nothing counted are controls, and a mutation check (dropping the `rate_limited` exclusion and one reached-host end) made that test and the migration test fail.

## Gate Runs

## Review And Closure
