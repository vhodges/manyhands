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
- 2026-12-10, Task 13: the owner approved two edits of existing test rows that K-14 changes, as named edits E-19 (`dispatcher_tests::failures_and_what_they_stop`, row "a Git error in recording", poll 2: `record:x` told once with `record_failed`, poll 1 unchanged; K-14 item 1) and E-20 (`setup_tests::adoption_registers_and_records`, the second run: its host scripted as pinned, the log `["observe"]`; K-14 item 2 and R-30). Nothing else in either test changes.
- 2026-12-10, Task 17 (final review A, I-1): a close that answers `ok`, `already_applied` or `discovery_pending` while the published primary shows no closure (ruling 7-11's unseen closure) is stopped and told: the run ends `close_stopped` with the code, the operator gets one `close:` notice, and the ticket is let go with no status written; nothing more is sent. Chosen over resending with a `run:` notice, or a Known Limit.
- 2026-12-10, Task 17 (final review A, M-1): a closure by a person judged with a transient code while the factory's close left its operation unfinished keeps the close owed and sends it again once; the library's refusal then finishes the request, and the next judgment pays it as `closed_elsewhere` (K-13's "closed by a person" row gains this transient case). Chosen over paying at once with the request left accepted.
- 2026-12-10, Task 17 (the fix wave's re-review, item 4): `operation abandon` refuses a close's operation (`reservation.rs:928-939`, `bind/abandon.rs:984-993`, pinned by `closure/run_pull_request_tests.rs:1904-1924`), so the `close:` notice's advice could not be followed. The owner chose to correct the text and follow up: the notice and the RFC say the operation is left unfinished and that no command abandons it yet; `operation resume` finishes it as a person's close, merging the primary as it now stands with no approval check, so it is resumed only after checking what moved; a follow-on ticket, vh-2twr9 (`01M9GN6FHPJM8SAGQN6RN7WCYN`, created and published 2026-12-10), gives a factory close a way to be abandoned. One small round before the fast tier also takes the re-review's three new Minors, with one scoped re-review. Chosen over making abandon reach a factory close in this Cycle, recommending resume, or deciding at review.
- 2026-12-11, after review-ready (Cycle 07's merge checklist, item 8): once Cycle 06c and Cycle 07 are both merged, a run that ends `failed:harness_failed` does not count as reaching the host. In Cycle 07 that end means the harness never ran (its R-17), so it is a failure of the host to start the run: the host backoff applies, and the ticket is charged neither a run toward `max_runs` nor a run without commits. `failed:pack_failed` still counts as reached, and `failed:prepare_failed` still does not. The Cycle that merges second applies the change: `RunEnded::reached_host()` (`records.rs:255`), the table rows that pin it, and amendments to this design's R-35 and F-13 and to Cycle 07's Known Limit. Chosen over keeping Cycle 06b's ruling 5-1, under which repeated machine-side failures would make a ticket stuck and never back the host off.
- 2026-12-11, after review-ready: Cycle 07 merges to main first, and this branch carries the merge (Cycle 07's checklist, items 1 to 9, with item 8 as decided above). The retest after the merge is the narrower set, not the whole fast tier: the static gates, `--lib factory::`, the CLI binary's tests, the `cli`, `mutation_contract` and `read_contract` targets, and the SSH targets `mutation_remote` and `cli_remote`; the merge review added this Cycle's own SSH case. Chosen over the whole fast tier (about 3 hours). The section "Merge With Cycle 07" records the work.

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
- 1-9 (Task 1 notes the checkpoint review asked for): M-5, a primary child that stops for anything not transient is let go with `let_go`; a `false` answer (a retained child, such as `identity_required`, which `refuse_divergence` should make unreachable) would leave its row held, and Task 1's code ignores it (task review Minor 1, deferred). M-6, a cleanup's own reservation answering `busy` or `poll_yielding` reads as `recovery_required` and so as a stop, not a transient one; the factory's clone is private to the dispatcher, so it is unlikely; recorded here, a Known Limit if the final review finds it reachable. M-12, a primary child that refuses after verifying its own earlier push stores `recovery_required` while the closure is on the remote; K-13's reading by state (closed by this close, unfinished) handles it in Task 7 — cost if wrong: in an unlikely case a primary child's row stays held, or a cleanup's `busy` reads as a stop rather than a wait; the final review triaged these.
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
- 7-2 (I-1): rows that count transient tellings read the notice log or the events, not `told_runs` (one row per subject and recipient, forgotten by `release_hold`) — cost if wrong: none in production; a row that read `told_runs` would miscount a telling.
- 7-3 (I-2, I-3, I-4): row 5 measures ticks 2 and 3; row 6's conflict is an overlapping edit (`status`) after the run's publication; row 4 moves the primary at K-5's step-1 poll and asserts one `ok` request — cost if wrong: none in production; a row would test another state than the plan's.
- 7-4 (I-5): a key-code close answer sets `StopReason::Key` itself, not through the poll — cost if wrong: none; the next poll stops on the key code anyway (as ruling 7-12).
- 7-5 (I-6): the action's workflow is read with `get`; a workflow missing at a later tick waits under `workflow_missing`; a restart row pins it — cost if wrong: a ticket whose workflow was removed waits, told, until the workflow returns or the ticket is cleared.
- 7-6 (concern 1): the paid mark, the result, the step and the owed notices are written in one transaction through a new `StepChange.paid` field in `records.rs` (outside Task 7's Files list, logged here) — Part F requires one transaction, and two would misread a restart — cost if wrong: a small records change in Task 7's commit.
- 7-7 (concern 2): `transient_code` is widened to `pub(crate)` and re-exported for the factory, not copied — one source for K-1's list; `promotion/run.rs` already selects the `document_promotion` SSH target — cost if wrong: none.
- 7-8 (concerns 3 to 5): `reconfirmation_required` is never answered as a code (the binding maps it to `external_change`), so no row of its own; `closed_elsewhere` prints no event (K-15 lists none); a transient wait is told once per distinct code (K-7's "once per reason") — cost if wrong: none.
- 7-9 (concerns 6 and 7): the first transient `cancelled` is marked on the owed row (`store.stopped`) so "cancelled twice" survives a restart; `BeforeCloseSent` is `WireHandle::before_close` (and the existing crash point `Where::BeforeCall(Acting, Close)`), with no new `Where` variant; Task 14 uses them — cost if wrong: none.
- 7-10 (concerns 8 and 9): rows 2 and 3 are folded now, 12/13 and 20/21 only with a unit test of K-13's choice; row 14 may accept either refusal code; any other row edit in phase 2 is reported to the controller first — cost if wrong: none in production; a table with a row more or fewer than needed.
- 7-11 (Task 7 review m-1): a close that answered `ok`, `already_applied` or `discovery_pending` while the published primary does not show the closure (`Judged::Unseen`) stays owed and is sent again; the final review's fix wave makes it tell once under `run:` with the code (Global Constraints: every wait is told) — probably unreachable, since those answers come after a remote outcome — cost if wrong: a silent resend until the fix wave.
- 7-12 (m-2): a key code on a closure this close made stops the dispatcher, where K-13's row 2 would owe and resend it — the next poll stops on the key code anyway — cost if wrong: none.
- 7-13 (m-3): the close action does not call `preview_ticket_closure`; an already-closed ticket is read from the ticket's files (as `let_go`'s `is_closed` does), and the factory's close previews in its own `prepare` (Task 2) — a departure from Part F's wording, within K-5 — cost if wrong: none found.
- 7-14 (review ⚠): after a close stops past its checkpoint, the next poll may answer `recovery_required` while the closure operation is unfinished, so `let_go` (which polls first) may wait, holding the ticket, until the operator recovers it; Tasks 14 and 15 observe it with a real stop, and Task 17 records it as a Known Limit if it holds — cost if wrong: a Known Limit missing.
- 7-15 (m-8): `primary_moving` is told whenever the tick's sendings are spent with the branch not settled, which also covers a peer pushing the ticket's branch at every sending — the wait is bounded and told — cost if wrong: a less precise reason.
- 9-1 (Task 9 report): with a `factory.toml` that cannot be read, `factory clear` treats every repository the store holds as listed, so it lists marks and failing-pack-out runs and no delisted run (which needs the file to tell) — K-10 is silent, and the dispatcher that carries a request out needs a readable file anyway — cost if wrong: a delisted run cannot be listed until the file reads.
- 9-2: the stored listing may hold a repository with no parts; Task 10 iterates over the parts — cost if wrong: none.
- 9-3: `find_ticket` also finds a ticket by its comments and events, so a ticket the store holds only by comments answers `already_applied` with its repository and no parts, not `item_not_found` (Task 3 review Minor 5); the contract row says so — K-10's "finds the ticket in the store" — cost if wrong: a "nothing to clear" answer where "not found" was expected.
- 10-1 (Task 10 checkpoint, B-1): the clearing rows run their clearing ticks with a configuration whose agents have no workers, count the clear run's own owed writes, count `clear:` notices by subject, limit their told checks to the subjects being cleared, and record `park_ready` through `run::calls` instead of a spoiler file — a worker retaking the ticket in the clearing tick made nine rows unpassable — cost if wrong: none.
- 10-2 (I-1): a `park_resolutions` row is trusted on restart only when its `resolved_at` is no earlier than the clear run's `began_at`, so a later request after a conflict at publication checks the worktree again (decision 7); a row pins it — cost if wrong: a park's worktree is checked once more after a restart; no other outcome changes.
- 10-3 (I-2, concern 4): a delisted repository's clone is found by the store's registered root or name (`FactoryStore::repository`), not the URL's last segment, and `run:` is forgotten under that name; a row registers a name that differs from its URL — cost if wrong: a delisted clone the store holds by neither root nor name is not found, so its `run:` stays told.
- 10-4 (I-3): a listed waiting run is ended first (`failed:cleared`, hold released) in its part's first transaction, then its refs deleted and its record removed, so it cannot move on mid-clear — cost if wrong: none found; a clear cut short between the end and the removal leaves refs that the next clear removes.
- 10-5 (I-4, concern 2): one clear run per repository the request lists; the request's result is the first non-`cleared` result in listing order, with one `cleared` event per run; row 31 gains a delisted second repository with a part — cost if wrong: a request's result reports one repository's outcome (refined by ruling 10-10).
- 10-6 (concern 1): requests are taken only in the tick's hosted block; production has no host before Cycle 07 and so no runs and no marks, and `factory clear` there answers `already_applied`; Cycle 07's `with_host` turns taking on — cost if wrong: none before Cycle 07.
- 10-7 (concern 3): a publication during a clear that answers `ticket_closed` or `remote_branch_deleted` re-parks the ticket with that reason (Cycle 06b's K-12), the request's result is that code with one `clear:` notice; the next clear clears it in the store only (decision 7) — cost if wrong: one more `factory clear`.
- 10-8 (concerns 5 and 6): a request covered by another run's result gets no `clear:` notice of its own; the hold's release is observed with no workers in the clearing tick (`holder == None`) — cost if wrong: the operator gets one `clear:` notice for the covering run, not one per request.
- 10-9 (concern 7): the three static gates run before Task 10's commit — cost if wrong: time only.
- 10-10 (Task 10 report): the request's result reads ruling 10-5 with K-10's exception: failures come first in listing order, and a run that cleared nothing (`nothing_to_clear`) does not hide one that cleared; each clear run prints its own `cleared` event with its own result — cost if wrong: a multi-repository request reports `cleared` where one repository had nothing left to clear.
- 10-11 (Task 10 review): a waiting run's part whose writes answer `ticket_closed` or `remote_branch_deleted` records that code as its result, leaves the record and tells `clear:` (the checkpoint's M-8); ruling 10-7's re-park governs a park's part — the outcomes converge (a closed ticket is not chosen; a deleted branch re-parks at the next run's first publication) — cost if wrong: one more `factory clear`.
- 10-12 (M-1): a waiting run ended `failed:cleared` keeps the `reached_host` it had, so it counts toward `max_runs` and, with outcome `no_change`, as a run that made no commit — it reached the host before it waited — cost if wrong: a cleared run brings a ticket closer to stuck.
- 11-1 (Task 11 report): `FactoryStatus.told` keeps its (subject, reason) pairs, which the existing test `status_of_a_factory` compares, and a new `told_to` holds (subject, recipient, reason); the published `told` entries and the human `told` lines carry the recipient from `told_to` — K-11's "told notices with their recipients" without an unnamed test edit — cost if wrong: two members where one would do.
- 11-2: the status's new string members (run kind and step, backoff reason, flag subject kind) carry their values in the schema's descriptions, not as `enum`s, since the published-enumerations registry test would need an unnamed edit — cost if wrong: a reader validating values gets no enum check.
- 11-3: `--id` of a ticket held in several repositories gives the first holder and marks and the first non-empty counts, and merges the runs newest first; a run's `ended_at` is its `updated_at` once its step is `ended` (no `ended_at` column) — K-11 is silent — cost if wrong: a multi-repository ticket shows one repository's marks.
- 11-4: `survey_at(.., now)` is added in `src/factory/dispatcher.rs` (outside the Files list) so the status reads backoffs and idle reasons at its own `now` (Task 8 review Minor 6) — cost if wrong: none.
- 12-1 (Task 12 report): the event `cleared` carries the design's members (`repository`, `ticket`, `request`, `cleared`, `result`); for a clear run that waited across ticks, `cleared` lists the parts recorded done, which may include one that came to `nothing_to_clear`, since per-part results are not stored — cost if wrong: the event can name a part that was already clear.
- 12-2: a request finished without a run of its own (nothing left to clear, or covered by an earlier clear, K-10's first rows) prints one `cleared` event naming the request's first listed repository with an empty `cleared` list — cost if wrong: a multi-repository request's event names one repository.
- 12-3: idle (K-12) is held by any owed notice left after a telling cut short (it was not attempted at the tick); a taken, unfinished clear request holds it through its unended clear run unless that run waits on its own told `run:` reason (ruling 12-4) — cost if wrong: `--until-idle` waits one tick more than needed.
- 12-4 (Task 12 review, fix round 1): idle excuses an unended run, of either kind, only by the told subject `run:<name>:<ticket>` under one of its own repository's names (the `factory.toml` entry's, the registered name, the URL's last segment); a `clear:` subject excuses nothing, because the dispatcher tells `clear:` only when a clear run has ended, and a clear run's waits are told under `run:` (`waits_on`, `not_listed`) — K-12's "told under `run:` or `clear:`" reads as the subjects production tells for a wait — cost if wrong: none, since no wait is told under `clear:`.
- 13-1 (U-2, Task 13): the pin of a repository in the factory's data is replaced by `host replace` run against the factory's data directory (`MANYHANDS_DATA_DIR=<factory>/data manyhands-cli host replace --repo <clone> --input <file>`), since the host verbs take no data-directory flag; setup's `host_replacement_required` message names that command with the host, the data directory and the clone — cost if wrong: the message names an environment variable the CLI's help calls advanced.
- 13-2 (Task 13): setup's step 4 now observes the host of a set-up repository too (R-30), so a set-up repository with no selected key answers `no_selected_key` where setup used to prune it silently; a factory with no selected key cannot poll, so saying so is the honest answer — cost if wrong: a rerun of setup without a key reports a code it did not before.
- 13-3 (Task 13): carried finding 5's check before resending covers a recorded poll left by an earlier run; a poll setup sends fresh is unchanged — cost if wrong: none (a fresh poll was already preceded by the cancelled check).
- 14-1 (Task 14): the plan's `BeforeCloseSent` hook is `WireHandle::before_close(2, ..)`, as `act_tests` uses it (`run::crash::Where` has no such point); the peer pushes ticket three's published ticket branch there, as the plan says — cost if wrong: none.
- 16-1 (Task 16): the amendments follow the code where it differs from the Cycle document, in the seven places Task 16's report lists (idle excused only by `run:`, ruling 12-4; `reconfirmation_required` never answered; the unseen-closure row, ruling 7-11; clear requests taken only with a host, ruling 10-6; three ranks in the notice order; the timeout checked in the run's own row and at each one-second step; a comment-only ticket `already_applied`, ruling 9-3) — cost if wrong: an amendment describes the code rather than the promise.
- 17-0 (Task 17): the static gates are not rerun at Step 1, since the last code commit (`084448ee`) passed them and only documents changed since; they run after the fix wave. The final whole-branch review is split into three reviews on the most capable model, by area of production code (A: the close with tips, the factory's close and the close action, with the security lens; B: the dispatcher, store, rails and notices; C: clears, status, setup, the CLI, schemas and the amendments), because the branch's diff (85 files, 25,270 lines) is too large for one reviewer to read whole; each triages the deferred minors of its area — cost if wrong: a defect between areas is caught only if one reviewer follows the call across.
- 17-1 (Task 17, final review): the fix wave takes every finding the three reviews mark Important or "fix before merge" (24 items, listed in the workspace's `final-review-fix-wave.md` and in Gate Runs below), with the owner's two decisions of 2026-12-10; every other deferred minor stays a follow-on or Known Limit as the reviews triaged it — cost if wrong: a deferred minor surfaces after merge.
- 17-2 (A-M-3): an unfinished factory close's safe recovery is `operation abandon` and then resetting the clone's branches, not `operation resume` (which merges what moved without the approval check); the `close:` notice and the amendments say so — cost if wrong: an operator follows a recovery the code does not support.
- 17-3 (C, not judged): `factory status --id` shows a flag's subject, which can name a path, ref or commit; K-11 lists the flag's subject in the detail, so it stays — cost if wrong: an operator's own `--id` output shows a path.
- 17-4 (fix wave, A-M-2): the Known Limit for a close stopped past its checkpoint is recorded as measured: the poll after such a stop answers `ok` in all four `tips_tests` rows after the checkpoint, so `let_go`'s poll is not refused and the repository is not skipped (`pause.rs` skips only on a `recovery_required` poll); ruling 7-14's held ticket and skipped repository do not happen, and `implementation-queues.md`'s Known limits says the poll answers `ok` and the run lets go — cost if wrong: a later write that meets the unfinished operation is not described by the limit.
- 17-5 (re-review of the fix wave): ruling 17-2 is withdrawn: its recovery (`operation abandon`, then a reset) cannot be followed, since abandon refuses a close's operation; the owner's decision of 2026-12-10 replaces it. The residual round (`fix-round-2.md` in the plan's workspace) is a second, small fix round after the final review's one fix wave, by the owner's choice — cost if wrong: one more scoped re-review.
- 17-6 (fast tier at `04fe7bb6`): the rails row "the timeout is seen at a one-second step of the wait between ticks" ended two runs under the fast tier's load and passed alone (102 s). Its clock is the wall clock plus what the sleeper skipped, and its backstop takes the lock at a fixed step 100 of the wait, so when the row's real time grows large enough the next tick comes, begins a second run and times it out too; the dispatcher did right. The row, and any other rails row with the same exposure, is made independent of real elapsed time, test only, in one more small round (`flake-round.md` in the plan's workspace) with a scoped review; the check after it is that table alone and the static gates, not the whole library target. The other failures of that run are not 06c's: `checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint` (code and test unchanged by 06c) passed alone, and the four desktop scheduler tests are the known load flakes (06c changes nothing under `src/desktop/`) — cost if wrong: a row that still flakes under load reds a later fast tier or native CI.
- 17-7 (flake round's review, 2 Minor): no code change. The round's report says a tick ends no run on a timeout, which is wrong (`run::advance` calls `rails::time_out`, `src/factory/run/after.rs:78-80`), but the row's guarantee holds: by the tick after the step that asked run 1 to end, run 1 has finished, run 2 is begun after the carry loop, and the hook takes the lock at the next step's sleeper call, before that step's `end_runs`. The check `seconds >= 60` stays rather than `>= 61`: it is read one step after the ask, and real time adds to the skewed clock, so neither bound is exact; `a_run_is_due_at_its_deadline` pins the boundary exactly — cost if wrong: a run ended a second early passes this row, and the boundary row still catches it.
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
- Task 8: complete (`8eabbb22`..`36754d2c`). `rails.rs` (timeout, R-17's precedence, counting, stuck, backoff, the R-35 mapping through one end writer), `stop --now` at ticks, wait steps, between notices and while draining, the drain counting listed repositories, the backoff in the choice, `last_run` per ruling 3-2 (`timed_out` and `stopped` move the baseline, `rate_limited` does not); the table `rails_tests::the_rails` (23 rows) and three unit tests red then green; eight existing hosted tables green; E-11, E-16, and E-17 and E-18 (approved by the owner 2026-12-10). Task review (most capable model): approved, 9 Minor deferred; five for the fix wave (the restart paths not forgetting `worker:`; two definitions of a start failure; a one-second window recording a natural end as timed out; `stop --now` acting before the lock check; a 10 s margin in `a_run_short_of_the_timeout`).
- Task 9: complete (`013144da`..`911a973e`). `factory clear --id` (catalog, dispatch, handler, schema and golden), `request_clear` listing per K-10 and R-22, the store migrated only when a request is written; the contract's taxonomy entry and row (100 verbs); named edits E-7 (its `factory clear` part), E-9's two sites, E-12, E-13; lib, cli, bin, mutation_contract and read_contract tests red then green by exact name. Rulings 9-1 to 9-3. Task review: approved, 5 Minor deferred (the bin module doc now wrong about `clear`, for the fix wave).
- Task 10: complete (`daec02b6`..`3c03585c`). The dispatcher's clear: requests taken in the hosted block from `pending_clears` (`start_clears` marks a request taken with its runs), one clear run per repository with no worker, the parts in order each recorded done with its store change, `park_ready` and the conflict park's resolution published, store-only parks and delisted parts, the waiting run ended first, `combine`, the event `cleared`; table `clearing` (32 rows, 82 s) and two unit tests red then green; Task 9's table and the existing tables reached, by exact name; E-11. Design checkpoint: 1 Blocking, 4 Important, ruled 10-1 to 10-9; 10-10 on the result rule. Task review (most capable model): approved; rulings 10-11, 10-12; 13 Minor deferred, three for the fix wave (store errors read as nothing to clear in `waiting_run` and on the delisted path; an earlier clear trusted by `by_the_clear`).
- Task 11: complete (`cc19bd67`..`b61a3152`). `factory status` shows unended runs with counts and last result, marked tickets, backoffs (read at the status's `now` through `survey_at`), pending clears, told notices with recipients, and a `clone_changed` repository's code; `--id` gives a ticket's detail and its runs (newest first, at most 50); `--watch` prints on change apart from elapsed seconds until Ctrl-C, through an injected seam; a Cycle 06b store reads as holding none of this Cycle's records. Named edits E-4, E-7 (status golden and schema), E-8. Tests red then green by exact name: lib 6, bin 11, cli 2, contract 3 (one format test written after the code, declared). Rulings 11-1 to 11-4. Task review: approved, 8 Minor deferred (the `told`/`told_to` overlap for the final review).
- Task 12: complete (`b287433e`..`17211fa5`). `Until::{Stopped, OneRun, Idle}`, `Dispatcher::until`, `StopReason::{Once, Idle}`; the event `cleared` given the design's members; every event and `stopped` with `once` and `idle` pinned by `each_event_reads_as_designed`; the texts F-19 lists rewritten (the CLI's `--once` and `--until-idle` now name Cycle 07; the contract rows and an amendment); E-5, E-6, E-7, E-11. Step 3's grep leaves only Cycle 06b history: `store.rs:30, 598, 632`, `records.rs:321`, `run/act.rs:405`, `run/after.rs:344`, `run/clear.rs:805, 829`, `clear.rs:81`, test comments and names that say what Cycle 06b built, and `docs/RFC/cli-contract.md:1109` (a dated amendment). Tests red then green by exact name (one test written after the code, declared). Rulings 12-1 to 12-4. Task review: 1 Important (idle matched told waits by ticket only), fixed in round 1 (`17211fa5`) and re-reviewed clean; 6 Minor deferred.
- Task 13: complete (`5c0e355e`..`e2264f00`). Carried finding 1: the dispatcher counts Git failures of the tick's recording and a run's `recorded` in memory and tells `record:<repository>` with `record_failed` at the second in a row, forgetting it when a recording succeeds; finding 2: setup's host check runs for a set-up repository too, before `prune`, and its `host_replacement_required` message names the command of ruling 13-1; finding 5: setup checks `cancelled` before resending a left-over poll and keeps its row. Three new tests red then green by exact name; E-19 and E-20 applied after the owner's approval (`e2264f00`), the two rows and five neighbouring setup and dispatcher tests green by exact name; no `tests/cli/factory.rs` case runs setup on a set-up repository. Rulings 13-1 to 13-3. Task review: approved, 4 Minor deferred; the E-19/E-20 diff checked by the controller against the approved wording.
- Task 14: complete (`429ad8c0`..`5851943f`). `review_approve_and_close` (A-14) drives three tickets through implementer, reviewer (the queue's owner told under `notify`), a person's approval and the closer: one closed by the dispatcher's identity on the bare remote's primary with no worker and its branch removed; one handed back `content_changed` with no close sent and its status unwritten; one handed back `close_refused` after a peer's push at `before_close(2, ..)` with the primary unmoved. Passes on Tasks 1 to 13 with no production change; `implement_refuse_and_park` green; two deliberate wrong expectations went red and were reverted. `RunWorld::with_agents` added as a helper. Ruling 14-1. Task review: approved, 6 Minor deferred.
- Task 15: complete (`38291663`..`084448ee`). `factory_publishes_and_closes_over_ssh` (A-15) in `remote_polling`: setup approves the host over SSH, definitions with a closer, a queue and `close` on `merge_ready` approved, a peer's ticket at `merge_approved`, a host defined over the public `WorkerHost`, `prepare_worker` and `pack_worker` with a harness that sets `merge_ready`; the dispatcher closes it over SSH: the remote primary holds the closure by `Manyhands Factory <noreply@manyhands.invalid>` with no worker, the ticket branch is gone, and `ssh_privacy` finds nothing in the events, the store or the logs. About 9 s; red with a wrong closer identity, then green. Task review: approved, 3 Minor deferred.
- Task 16: complete (`084448ee`..`3134f8bd`). D-1 in `docs/RFC/implementation-queues.md`, D-2 in `docs/RFC/cli-contract.md`, D-3 in `docs/RFC/git-workflow-and-conflict-recovery.md`, dated 2026-12-10 and naming this Cycle; 223 claims cited (Amendment Citations below), 8 code-only. Ruling 16-1. Task review: 42 claims sampled, all supported; approved, 5 Minor deferred (wording, for the fix wave).
- Task 17: review-ready (`3134f8bd`..`c9037f2a` for code, ledger commits after). The final review in three areas (ruling 17-0), one fix wave (`26cb9e1c`, `7363ba5a`, `19dce1f1`, `6c4591de`), a residual round by the owner's choice (`04fe7bb6`), and a test-only round after the fast tier (`c9037f2a`), each with a scoped re-review; the gates in Gate Runs; `git merge-tree --write-tree HEAD origin/main` clean. Closure waits for the owner's review.

## Red Runs

- Task 1, `repository::closure::tips_tests::a_close_with_tips`: phase 1, 15 rows, 14 red against a `todo!()` stub, the control green; phase 2, 17 rows, 16 red, the control green; then green. Three rows ("nothing moved", "cancelled before the checkpoint", "a key that cannot be used") were green on a stub that delegated to `close_ticket_observed`: they pin behavior that stays as it is, and are red only through `todo!()` (checkpoint M-8). `transient_stops_are_those_whose_code_is_k1s_list` had no red run (task review Minor 3); it is a classification table that a constant stub would fail.
- Task 2, `repository::mutation::bind::factory_close_tests::the_factory_close`: phase 1, 13 rows, 12 red at `todo!()` stubs, the control green; phase 2, 16 rows, 15 red, the control green; then green (25.7 s).
- Task 7, `factory::act_tests::the_close_action`: phase 1, 29 rows, all red against an empty `close` arm (85 s); phase 2, the changed table (rows 2 and 3 folded; 13 and 21 folded into K-13 unit tests `factory::run::act::judge_tests`; rows 4, 5, 6, 17, 22 reworked per 7-2 and 7-3; three new rows) red again with the arm emptied, then green (146 s). Test-support edits under P-1/E-14: `Wire`'s `answer_close`, `before_close`, `answer_sync(nth, code)`, `closes`, `order` and `Sent::Close`, and the `sends()` helper's `Close` arm.
- Task 3: 16 tests red against stubs, then green; the `counts_follow_the_rules` rows that expect nothing counted are controls, and a mutation check (dropping the `rate_limited` exclusion and one reached-host end) made that test and the migration test fail.
- Task 10, `factory::clear_tests::clearing`: phase 1, 32 rows, all red against the waiting arm (67 s); phase 2, the reworked table (ruling 10-1) red again with stubs for `park_ready` and `combine`, and the two new unit tests red; then green (82 s).

## Amendment Citations (Task 16)

Each claim of D-1 to D-3 (`3134f8bd`) with the test or line that shows it, as Task 16 recorded them; claims marked code-only have no test. Re-checked after Task 17's fix wave.

Abbreviations: `AT` act_tests.rs, `RT` rails_tests.rs, `CT` clear_tests.rs, `UT` until_tests.rs, `NT` notices_tests.rs, `TT` repository/closure/tips_tests.rs, `FCT` repository/mutation/bind/factory_close_tests.rs, `LF` repository/mutation/bind/lifecycle_factory.rs, `PR` repository/promotion/run.rs, `disp` factory/dispatcher.rs, `rec` factory/records.rs, `act`, `after`, `passed`, `clr` factory/run/{act,after,passed,clear}.rs, `clrcmd` factory/clear.rs, `BD` bin/manyhands-cli/dispatcher.rs, `BDT` its dispatcher_tests.rs. All paths are under `src/` unless they start with `tests/`; `AT`, `RT`, `CT`, `UT`, `NT` and the `factory/` files are under `src/factory/`. A row of a table test is cited by its file line (the label), the test being the function above it: `AT 205` is a row of `actions_after_a_run` (`AT:202`); `AT 949-1060` are rows of `the_close_action` (`AT:946`); `RT 219-307` are rows of `the_rails` (`RT:216`); `CT 753-877` are rows of `clearing` (`CT:672`); `UT 376`, `499` are the tables of `once_stops_after_the_first_run` and `until_idle_stops_when_nothing_is_left`.

#### D-1a: The factory directory

| # | Claim | Evidence |
| --- | --- | --- |
| 1 | `run_timeout_minutes` 1 to 1,440, default 180; `max_runs` 1 to 1,000, default 15; `rate_limit_backoff_minutes` 1 to 1,440, default 30 | `factory/config.rs:34-42, 331-345`; `config_tests::the_rails_keys_parse` (`config_tests.rs:141`, rows for each bound and the absent row) |
| 2 | A non-integer is `wrong_type`, an integer outside the range `out_of_range`, keyed by the key's name | `config.rs:457-471`; `config_tests.rs:141` rows "a string timeout", "a float max_runs", "a zero timeout", "1001 runs" |
| 3 | The template names each key once as a commented example line that parses once uncommented | `config.rs:57-66`; `config_tests::the_template_names_the_rails_keys` (`config_tests.rs:265`) |
| 4 | The skill and plugin sources and the sandbox's extra paths are still unknown keys and a problem | `config.rs:326-349` (only the named keys parse; `other` is `UnknownKey`) |
| 5 | The `rails` migration runs in one transaction and rebuilds the run records (kind `clear`, steps `acting` and `clearing`, outcome `cleared`, action, ending, reached host) | `factory/store.rs:627-691`; `records_tests::the_rails_migration_upgrades_cycle_06bs_store` (`records_tests.rs:1885`) |
| 6 | `reached_host` is 1 for a Cycle 06b run that ended `exited`, `interrupted`, `failed:harness_failed`, `failed:pack_failed`, and for a run unended at `running` or later | `store.rs:654-665`; `records_tests.rs:1885` |
| 7 | The owed write can be a `close`; each notice told is kept by recipient, every old row the operator's | `store.rs:670-692`; `records_tests.rs:1885` |
| 8 | It adds the owed notices and attempts, worker backoffs, clear requests, the run a ticket's runs are counted after, the operator's resolutions of parks | `store.rs:693-730` (`notice_outbox`, `notice_attempts`, `worker_backoffs`, `clear_requests`, `ticket_counts`, `park_resolutions`) |
| 9 | It runs once and keeps every row | `store.rs:733-738`; `store_tests::the_store_is_private_and_migrates_once` (`store_tests.rs:289`); `records_tests.rs:1885` |
| 10 | `factory run` migrates the store | `BD:566` (`open_or_create`), `store.rs:306` |
| 11 | `factory clear` migrates it when it writes a request | `clrcmd:160-190`; `clear_tests::a_clear_migrates_a_cycle_06b_store` (`CT:488`) |
| 12 | `factory status` opens a store as it is and reads an unmigrated one as holding none of it | `store.rs:283-285` (`open_existing` migrates nothing); `status_tests::status_of_a_cycle_06b_store_holds_none_of_this_cycles_records` (`status_tests.rs:1084`) |

#### D-1b: The dispatcher

| # | Claim | Evidence |
| --- | --- | --- |
| 13 | A published run reads the status at the published branch tip, or the published primary when the branch has none, and the workflow's action for it | `act.rs:34-42`; `passed.rs:239-247` |
| 14 | With no approved workflow the run waits at `published` and the operator is told once under `run:` with `workflow_missing` | `passed.rs:239-242`; `AT 221` |
| 15 | With no action it goes to letting go with outcome `published` | `passed.rs:249-264`; `AT 209` (control) |
| 16 | With an action it goes to `acting` with the action recorded in the same transaction | `passed.rs:253-265`; `AT 205` |
| 17 | The action is decided once; a restart at `acting` or `published` does what is recorded | `act.rs:54-60`; `AT 229`, `AT 233` |
| 18 | A status a person set during the run, merged at publication, is the status acted on | `AT 213` |
| 19 | A run that made no commit, was flagged or was parked has no action | `passed.rs:65-82, 250` (only `finish_published` sets outcome `published`); `AT 217` (flagged control). Parked: code only |
| 20 | `notify` owes the person one notice with reason `notify`, subject `notify:<repository>:<ticket>:<run>`, and goes to letting go in the same transaction | `act.rs:67-108`; `AT 205`; `NT 383-393` (`TICKET_SUBJECTS`) |
| 21 | A run whose `notify` result is recorded tells nobody again | `act.rs:77`; `AT 225` |
| 22 | An action never writes the status; a handed-back ticket keeps it | `act.rs:331-360` (no status write); `AT 977` ("the status kept"), `record_removed_status_kept` (`AT:933`) |
| 23 | The lock is checked before the action, each publication, owing the close and each sending | `act.rs:367, 511, 578`; `run.rs:1108`; `AT 1048` |
| 24 | Step 1 polls and records | `act.rs:378` |
| 25 | Step 2 brings in, removes the worker record when the branch names it, publishes at most four sendings until the branch equals its copy, contains the primary, names no worker | `act.rs:385-464, 239-247, 396-404`; `run.rs:128`; `AT 949`, `AT 957` |
| 26 | The closed ticket carries no worker record on the primary | `AT 949`; `record_removed_status_kept` (`AT:933`) |
| 27 | A conflict bringing in or at a publication hands back with `conflict` | `act.rs:388-393, 429-434`; `AT 965` |
| 28 | A deleted published branch hands back with `remote_branch_deleted` | `act.rs:423-428`; `AT 969`, `AT 1004` |
| 29 | A ticket closed already, or `ticket_closed` at a publication, is `closed_elsewhere` and no close is sent | `act.rs:222-234, 422, 481-483, 548-559`; `AT 973`, `AT 1000` |
| 30 | A primary that moves at every sending leaves the run at `acting`, told once with `primary_moving` | `act.rs:465-475`; `AT 961` |
| 31 | Step 3: T and P, the approval check with records read after steps 1 and 2 and the tick's workflow; a void hands back with the check's reason | `act.rs:476-508`; `AT 977`, `AT 980`, `AT 984` |
| 32 | Step 4: the close is owed under a new request ID with T and P, stored before it is sent | `act.rs:515-535`; `AT 1052` |
| 33 | It closes no ticket whose approval was not checked against the tips the close is given | `act.rs:476-536` (the only path to `send_close` from `close`); code only |
| 34 | A hand-back is told to the person under `handback:` with its reasons; result `handed_back`; event printed; the run goes to letting go | `act.rs:249-265, 331-360`; `AT 977-1004`; `NT 383-393` |
| 35 | The publisher's `close` calls `factory_ticket_close` and answers the code and whether the registry holds an unfinished closure operation | `disp:122-176`; `repository/mutation/execute.rs:107-145` |
| 36 | The call is `ticket close` through the request boundary, for the dispatcher alone, no `Mutation` names it | `execute.rs:96-123`; `LF:1-45` |
| 37 | The tips are members of the request's digest; other tips with the same ID answer `request_mismatch` | `LF:146-162`; `FCT` row "different tips are different requests" (`FCT:1159`, table `FCT:1225`) |
| 38 | No confirmation for the factory's close; `ticket close` from every front end still needs it | `LF:133-135`; `FCT` rows "ticket close still needs its confirmation (control)", "it closes with no confirmation" (`FCT:583, 626`) |
| 39 | A request not begun previews first and writes nothing for a blocked preview or a ticket branch that is not T (`external_change`) | `LF:84-117`; `FCT` rows "a context that moved" (`FCT:696`), "a ticket a person closed" (`FCT:767`), "an operation in the way" (`FCT:796`) |
| 40 | The same request ID returns a finished request's stored answer and continues an unfinished one with its tips | `FCT` row "a finished request answers again" (`FCT:672`), "cancelled before the checkpoint" (`FCT:832`) |
| 41 | A non-transient answer finishes the request whatever its operation did; a transient one leaves it unfinished | `LF:120-126`; `PR:1734-1749`; `tips_tests::transient_stops_are_those_whose_code_is_k1s_list` (`TT:1452`) |
| 42 | After every answer it polls and records; only a failing store or a key code stops the handling | `act.rs:582-589`; `AT 1012`, `AT 1016` |
| 43 | It reads whether the primary shows the ticket closed and by whom (`closed_by` the dispatcher's identity is this close's) | `act.rs:205-218, 591-593`; `AT 1036` |
| 44 | It reads whether the registry holds the closure operation unfinished | `disp:147-176`; `execute.rs:133-145` |
| 45 | The effect is chosen by those states, then by the code | `act.rs:150-193`; `judge_tests::k13_chooses_by_state_then_unfinished_then_code` (`act.rs:694`) |
| 46 | A close the answer pays is marked paid in the transaction that records its result | `act.rs:299-327`; `rec:853` (`StepChange.paid`) |
| 47 | Closed by this close, nothing unfinished: result `closed`, `closed` printed | `act.rs:610-627`; `AT 949` |
| 48 | Closed by this close, unfinished, transient code: not paid, sent again at the next tick before any poll, code told once under `run:` | `act.rs:153-157, 665-682`; `run.rs:1292-1330`; `AT 1032` |
| 49 | Closed by this close, unfinished, other code: `closed`, cleanup recorded, one `close:` notice | `act.rs:157, 267-286, 610-627`; `AT 1036` |
| 50 | Closed by a person: `closed_elsewhere`, with the `close:` notice when an operation is left | `act.rs:158-160, 628-640`; `AT 1040`, `AT 1000` |
| 51 | Not closed, key code: the dispatcher stops with that code, the close stays owed | `act.rs:162-167, 669-671`; `AT 1024` |
| 52 | Not closed, other transient code: sent again next tick, told once under `run:`; a second `cancelled` is a stop | `act.rs:168-177, 665-682`; `AT 1008`, `AT 1020` |
| 53 | Not closed, `ok`, `already_applied`, `discovery_pending` with no closure to see: not paid, sent again | `act.rs:178-185, 683`; `k13_chooses_by_state_then_unfinished_then_code` (`act.rs:694`: `ok`, `already_applied`, `discovery_pending` with no closure give `Unseen`); no table row |
| 54 | Not closed, nothing unfinished: handed back, `close_refused` for `external_change` and `merge_required`, else the code | `act.rs:186-190, 197-202, 641-643`; `a_refusal_of_the_tips_is_close_refused_and_any_other_code_is_itself` (`act.rs:762`); `AT 992`, `AT 996` |
| 55 | Not closed, unfinished, any other code: `close_stopped` with the code, printed, one `close:` notice, never sent again | `act.rs:186-188, 644-664`; `AT 1028`, `AT 1020` |
| 56 | A run whose action notified, handed back or stopped its close lets go whatever `take` says | `after.rs:807-823`; `AT 205` and the hand-back rows |
| 57 | The worker record is removed and published when there is one; the hold is released | `after.rs:843-879, 669-707`; `AT 205` |
| 58 | A closed ticket has only its hold released | `after.rs:776-779` |
| 59 | `end(grace)` asks the host to end the harness without blocking, no-op for an ended run; `RateLimited` is the host's report; the signals are the host's | `worker.rs:170-188` |
| 60 | The dispatcher asks once, with 60 s; the ending is recorded in one transaction before the host is asked; `ending_run` printed | `rails.rs:95-141`; `disp:72`; `RT 219`; `a_run_is_due_at_its_deadline_and_the_events_print` (`RT:1356`) |
| 61 | A run past the timeout is asked to end at its row in a tick and at each one-second step | `after.rs:79`; `rails.rs:48-53, 145-153`; `disp:3010`; `RT 219`, `RT 227` |
| 62 | It ends `timed_out` whatever the host reports unless `RateLimited` | `rails.rs:83-88`; `RT 219`, `RT 231` |
| 63 | Its work is packed out, checked and published as any run's | `RT 219` |
| 64 | Which ends reached the host | `rec:217-262`; `the_ends_write_reached_host` (`RT:1321`); `RT 283` |
| 65 | A ticket's counted runs: kind `run`, reached the host, ended, after the clear's run, not `rate_limited` | `rec:2630-2653`; `counts_follow_the_rules` (`records_tests.rs:2808`); `stuck_and_the_baseline_follow_the_ends` (`RT:1425`) |
| 66 | Counted across the ticket's agents | `rec:2648-2653` (no agent in the query) |
| 67 | A counted run made no commit when `no_change` or `interrupted`, `timed_out`, `stopped`, `failed:harness_failed`, `failed:pack_failed` | `rec:2666-2672`; `RT 1182`, `RT 1486` |
| 68 | Unreached, release, clear and `rate_limited` runs count for nothing and break no row | `rec:2648-2653`; `RT 1500`, `RT 1515`, `RT 283` |
| 69 | Stuck at `max_runs` counted runs, or two counted runs with no commit, unless the ticket is closed or the run closed it | `rails.rs:30-44`; `after.rs:783-796, 884-892`; `RT 235`, `RT 239`, `RT 243`, `RT 247`, `RT 251` |
| 70 | The run lets go whatever `take` says, the mark is written with the release, `stuck` printed | `after.rs:669-707, 816-823`; `RT 235` |
| 71 | Its person and the operator are told once; no worker takes it until cleared | `disp:2537-2585`; `choose.rs:367-378`; `NT 450` (row `stuck`); `RT 235` ("not taken again") |
| 72 | Backoff after a `rate_limited` run | `rails.rs:210-265`; `RT 255` |
| 73 | Backoff after a second run in a row whose host failed to start it; `not_started` neither fails nor breaks the row | `rails.rs:223-234`; `rec:2721-2745`; `RT 263`, `RT 267`, `RT 271`, `RT 275`, `RT 279` |
| 74 | `host_failed` tells the operator once under `worker:<worker>` | `rails.rs:246-259`; `RT 263` |
| 75 | The backoff is written with the run's end, from the earlier of the run's end and the clock, never recomputed | `rails.rs:217-245`; `rec:2690-2717`; `RT 259`, `RT 842`, `RT 851` |
| 76 | `backing_off` is printed | `rails.rs:260-264`; `RT 1356` |
| 77 | A worker in backoff makes no choice and keeps its ticket | `choose.rs:200`; `RT 255`, `RT 851` |
| 78 | A run that reaches the host forgets the `worker:` subject | `rails.rs:224-226, 195-199`; `RT 263` |
| 79 | This bounds Cycle 06b's host-keeps-failing limit | follows from 73 to 77; `RT 263`, `RT 271` |
| 80 | Stop requests are taken at the start of a tick, each one-second step and before each notice; the strongest kind is kept | `disp:1491-1500, 1562, 2748-2757, 3010`; `RT 295`; `a_stop_between_notices_ends_the_telling` (`NT:1075`) |
| 81 | A `stop_now` ends every live run at `started` or `running` of a listed repository once, with `stopped` and 60 s | `rails.rs:95-141, 158-181`; `RT 287` |
| 82 | Then it stops as for `stop`: no run begins, no clear is taken, runs in flight finish, it stops when none is at `running` in a listed repository | `disp:1680, 3039-3053, 3126-3140`; `RT 287`, `RT 303` |
| 83 | A `stop_now` with a `stop`, or during a drain, ends the runs too | `disp:1495, 3010`; `RT 291`, `RT 295` |
| 84 | Such a run ends `stopped` unless `RateLimited`, is published, counts as no commit | `rails.rs:83-88`; `rec:2666-2672`; `RT 287`, `RT 1486` |
| 85 | Narrows 06b's stop-seen-between-ticks limit | `disp:2995-3030` (steps), `2748-2757`; `RT 227` |
| 86 | `factory clear` records a request and the dispatcher carries it out | `clrcmd:160-190`; `clr:125`; `tests/cli/factory.rs:2642` (`factory_clear_records_a_request`) |
| 87 | Requests are taken at a hosted tick after the owed writes and polls, before the runs, unless a stop or a drain | `disp:1580, 1676-1695`; `CT 765` |
| 88 | A request waits while an unlisted run of its ticket is unended in a listed repository, or a clear run is unended | `clr:140-175`; `CT 757`, `CT 761`, `CT 1479`, `CT 1529` |
| 89 | A request an earlier clear run covered is finished with its result | `clr:220-255`; `CT 769` |
| 90 | A request that lists no part is finished with `nothing_to_clear` | `clr:184-196`; code only |
| 91 | One `clear` run, no worker, no agent, at `clearing`, per repository with parts | `clr:197-205`; `CT 753`, `CT 873`, `CT 1047` |
| 92 | Parts in order flag, park, stuck mark, waiting run | `rec:433-451`; `clr:366-380`; `what_a_clear_lists` (`CT:157`, row "a flag, a park and a stuck mark of one repository come in order"); `CT 777` |
| 93 | A waiting run is at `returned` with pack out owed and failing (listed) or unended at any step (delisted), owing no unpaid write | `clrcmd:83-103`; `CT:157` rows ("a run at returned...", "an unended run, at running, of a repository factory.toml no longer lists", "such a run that owes an unpaid sync is not listed") |
| 94 | It is ended `failed:cleared`, `no_change`, hold released, before its refs are deleted; the record is removed and published as letting go does | `clr:830-905`; `CT 841`, `CT 845`, `CT 853` |
| 95 | A part no longer so is `nothing_to_clear` | `clr:664-700`; `CT 849`, `CT 865` |
| 96 | Each part is recorded done with its store change; a restart goes on from the next | `clr:361-430`; `CT 837` |
| 97 | A part's subject is forgotten for every recipient when cleared, `run:` when the result is `cleared` | `clr:541-552, 476-490`; `CT 753`, `CT 1389`, `CT 1422`, `CT 1640` |
| 98 | A run's result is the first that is neither `cleared` nor `nothing_to_clear`, else `cleared` if any, else `nothing_to_clear` | `clr:40-55`; `a_requests_result_combines_its_runs` (`CT:549`) |
| 99 | The clear run ends with outcome `cleared`, prints `cleared`, owes one `clear:` notice for another result; the last run finishes the request | `clr:432-512`; `CT 1011`, `CT 1020`, `CT 1047`, `CT 1364`, `CT 1394` |
| 100 | A request is taken only by a dispatcher with a host, so none is carried out in this release; status lists it as pending | `disp:1456` (`with_host`, no caller outside tests), `1580, 1689`; `status_shows_runs_marks_backoffs_and_clears` (`status_tests.rs:520`) |
| 101 | `--once`: no run of kind `run` while one is unended or one it began ended having reached the host; an unreached run does not count | `disp:2036-2060, 2343-2366`; `UT 376` rows 1 and 3 |
| 102 | It stops with `once` at the end of the tick at which such a run has ended | `disp:1853-1866`; `UT 376` row 2 |
| 103 | `--until-idle`: stops with `idle` after the notices when no worker chose, none in backoff holds a ticket, no clear untaken, every owed notice attempted, every unended run waits on a told `run:` reason | `disp:1868-1919`; `UT 499` rows |
| 104 | The name is the `factory.toml` name, the registered name or the URL's last segment | `disp:1921-1943`; `UT 499` rows "a run: wait told under another repository's name does not excuse this run", "a clear notice... excuses no clear run" |
| 105 | Neither applies to a dry run, a tick that took a stop, or a draining dispatcher | `disp:1827`; code only |
| 106 | Both stop as a stop request does | `disp:3126-3140`; `UT 376` row 1 |
| 107 | `once` and `idle` have code `ok` and are told to nobody | `disp:556-575`; `once_and_idle_are_not_causes` (`UT:292`) |
| 108 | The CLI's `--once` and `--until-idle` still answer `command_unavailable` with the Cycle 07 text | `BD:514-526`; `tests/cli/factory.rs:2394, 2400`; `run_refuses_before_the_lock_in_order_and_creates_nothing` (`BDT:1281`, rows at 1296-1305) |
| 109 | An owed close is sent again under its ID and tips after the other owed writes and before the tick's polls | `run.rs:1247, 1292-1330`; `disp:1603-1612`; `AT 1052`, `AT 1056` |
| 110 | A run at `acting` does the recorded action; `notify` tells nobody again; an unpaid close is sent again; a close not yet owed is prepared again | `run.rs:1394`; `act.rs:45-61`; `AT 225`, `AT 229`, `AT 1060` |
| 111 | A clear run at `clearing` goes on from the first part not done | `clr:361-430`; `CT 837` |
| 112 | A resolution recorded after the clear run began is not judged again; an earlier one is not trusted | `clr:711-718`; `CT 817`, `CT 837` |
| 113 | A run being ended when the dispatcher stopped ends with its recorded ending | `rails.rs:76-78`; `after.rs:175, 377`; `RT 307` |
| 114 | A backoff is read as written | `rec:2690-2717`; `RT 259` |
| 115 | The seven events are one line each with their members; `once` and `idle` join the stop reasons | `disp:631-790, 1007-1090, 502-552`; `each_event_reads_as_designed` (`UT:258`) |
| 116 | `run_ended` is printed at every end but a clear run's own; its `end` gains `timed_out`, `stopped`, `rate_limited`, `failed:cleared` | `run.rs:1764-1775`; `clr:869` (the only `ended(...)` call in `clear.rs`; the clear run's end prints `cleared`, `clr:487`); `rec:217-246`; `RT 219`, `RT 255`, `CT 841` |
| 117 | `unreadable` applies when the governing repository's clone is missing, not registered or changed | `factory/pause.rs:205-216`; `skips_and_pauses` rows (`pause_tests.rs:416-436`) |
| 118 | A governing repository skipped for another reason (CI rule unconfirmed) does not pause what it governs | `pause.rs:205-216`; `pause_tests.rs` row "a hub skipped for its CI rule still governs the repository it serves" (`pause_tests.rs:390`) |
| 119 | No host in production: `Dispatcher::with_host` has no caller outside tests; a tick without a host runs no step | `disp:1456, 1580` (grep: no caller in `src/bin`) |
| 120 | A close that stops after its checkpoint is told, never sent again, its operation left unfinished | `act.rs:644-664`; `AT 1028`, `AT 1036`; `TT` rows "the primary moved at the checkpoint hook" (`TT:1081`), "a peer pushed the ticket's branch after the checkpoint" (`TT:1203`) |
| 121 | `operation resume` sends it again as a close with no tips | `src/repository/closure/lifecycle.rs:120-134` (`tips: None`); `TT:1238` comment; see concern 2 |
| 122 | A person's push after the synchronization stops the guarded removal; the ticket is closed and published | `TT:1203` (row "a peer pushed the ticket's branch after the checkpoint") |
| 123 | A run owing a write in an unlisted repository is neither listed by `factory clear` nor waited for, and stays | `clrcmd:83-86`; `CT 857`; `CT:157` row "such a run that owes an unpaid sync is not listed" |
| 124 | A park cleared in the store only leaves what its run brought into the clone's ticket branch | `clr:698-704`; `CT 821`, `CT 825` (nothing published) |
| 125 | Notices are told at least once: a stop between the command and its record tells it again | `disp:2837-2935`; see concern 5 |
| 126 | The timeout reads the dispatcher's clock, the wall clock in production | `BD:579` (`SystemClock`); `rails.rs:145-153` |
| 127 | A backoff is per worker | `store.rs:706-711` (`worker_backoffs`, one row per worker) |
| 128 | A clear takes effect only while a dispatcher runs | `clr:125`; `disp:1580`; `status_tests.rs:520` (pending clears listed) |
| 129 | `--watch` reads every second | `BD:1376` (`WATCH_INTERVAL`); `watch_prints_on_change_until_interrupted` (`BDT:671`) |

#### D-1c: The approval check

| # | Claim | Evidence |
| --- | --- | --- |
| 130 | The dispatcher does not hold the repository's lock from the check through the close; the lease is the library's | `repository/coordination.rs:140` (`repository_lease` is `pub(super)`); `act.rs:363-536` (no lease taken); code only |
| 131 | The check runs against T and P read after the dispatcher's poll and publication | `act.rs:453-475, 239-247, 476-508` |
| 132 | The close is given the same two commits as `ClosureTips` | `act.rs:529-533`; `repository/closure/mod.rs:424` |
| 133 | It refuses before its checkpoint, writing nothing or only its answered record, when the ticket's branch is not T or the primary is not P | `PR:723-727`; `TT` rows "the clone's ticket branch moved", "tips name an untracked primary" (`TT:765, 785`); `FCT` rows "a context that moved" (`FCT:696`), "a primary that is not the tips'" (`FCT:729`) |
| 134 | It never merges what moved after them | `TT` rows "a peer pushed the primary" (`TT:888`), "a peer pushed the ticket's branch" (`TT:836`), "a poll brought the moved primary in" (`TT:1119`) |
| 135 | The dispatcher checks the machine's lock before each publication, the close and each sending | `act.rs:367, 511, 578`; `run.rs:1108` |
| 136 | No confirmation | `LF:133-135`; `FCT:583, 626` |
| 137 | A void or missing approval hands back with the check's reason and tells the person | `act.rs:502-508`; `AT 977`, `AT 980`, `AT 984` |
| 138 | A close that stops is judged by what it did; ended before checkpoint hands back with `close_refused` for a refusal | `act.rs:150-193, 197-202`; `AT 992`, `AT 996` |
| 139 | A transient stop is sent again under the same ID and tips | `act.rs:153-177`; `AT 1008`; `TT` row "a transient stop after the checkpoint" (`TT:1297`) |
| 140 | Any other stop after the checkpoint is reported and never sent again, operation left to recovery | `act.rs:644-664`; `AT 1028`, `AT 1036` |
| 141 | A closure with the dispatcher's identity as `closed_by` is this close's and is `closed` whatever stopped after it | `act.rs:152-157, 205-218`; `AT 1036` |
| 142 | The merge the check judges is the merge of T and P that the close performs | `TT:1066-1068` (comment "The closure merged over the primary the tips named"), row "nothing moved" (`TT:738`) |

#### D-1d: Safety rails, notices and operating commands

| # | Claim | Evidence |
| --- | --- | --- |
| 143 | The dispatcher sends no signal itself, only asks the host | `worker.rs:183-187`; `rails.rs:133` |
| 144 | A run counts toward the maximum only when it reached the host | `rec:2648-2652`; `RT 283`, `RT 1515` |
| 145 | A rate-limited run counts toward nothing, is published as any run's, and its worker rests | `rec:2648-2652`; `RT 255`, `RT 1500` |
| 146 | A ticket whose run closed it is never made stuck | `after.rs:783, 884-892`; `RT 247`, `RT 251` |
| 147 | Stuck at `max_runs` counted runs or two counted runs with no commit | `rails.rs:37-41`; `RT 235`, `RT 239`, `RT 1450-1486` |
| 148 | A ticket's person: assignee at the published branch tip, else at the published primary, else the queue's owner, else the operator | `factory/recipients.rs:29-54`; `who_is_told` (`NT:450`, rows 1 to 4) |
| 149 | An invalid assignee or owner is passed over; a ticket whose file is at neither tip goes to the operator | `recipients.rs:30-54`; `NT:450` rows "an invalid assignee is passed over...", "a ticket whose file is at neither..." |
| 150 | Recipients are resolved when a notice is told, not owed | `disp:2666-2705, 2782-2829` |
| 151 | A person whose identity is the operator's is told once, as the operator | `disp:2820-2828`; `NT:450` row "an assignee that is the operator..." |
| 152 | `flag:`, `park:`, `stuck:` go to the person and the operator; `notify:`, `handback:` to the person; `close:`, `clear:`, `worker:`, `record:` to the operator | `NT 383-393` (`TICKET_SUBJECTS`) and `who_is_told`; `act.rs:96, 260, 273`; `rails.rs:246-252`; `disp:2579` |
| 153 | `run:` also says `workflow_missing`, `primary_moving` and the code of a close sent again | `passed.rs:240`; `act.rs:373-375, 473, 672` |
| 154 | The notice command runs once per recipient with `MANYHANDS_NOTICE_RECIPIENT` | `factory/notice.rs:180`; `disp:2850-2857` |
| 155 | A recipient is told once per reason; a new reason tells again; a failed recipient is retried, a told one is not | `told_once_per_recipient_and_reason` (`NT:643`) |
| 156 | A step's notices are written in the step's transaction and told from the store; the owed notice is removed with the last recipient's record | `rec:829-870` (`StepChange.notices`); `disp:2837-2935`; `the_outbox_survives_a_stop` (`NT:729`) |
| 157 | Flags, parks and stuck marks are told from the ticket's state at every tick | `disp:2537-2585` |
| 158 | A notice owed for an unlisted repository goes to the operator alone with an empty repository name | `disp:2399-2415`; ruling 5-1; code only |
| 159 | One order: never attempted (owed first), then told, then failed, each oldest first | `rec:2401-2433`; `a_failing_recipient_does_not_starve_the_rest` (`NT:951`) |
| 160 | 60 s per tick spent on notice commands, none started with less than 30 s left | `disp:51, 56, 2725`; `notices_keep_to_the_budget` (`NT:832`) |
| 161 | Before each notice: a stop request (kept with its kind), a lost lock, a Ctrl-C made since the telling began | `disp:2748-2767`; `a_stop_between_notices_ends_the_telling` (`NT:1075`) |
| 162 | `record:<repository>` is told once when recording fails on Git at two ticks in a row, forgotten when it succeeds | `disp:64, 2462-2494`; `a_recording_that_fails_twice_is_told` (`dispatcher_tests.rs:3673`) |
| 163 | `factory clear` finds the ticket across every repository the store holds, listed or not, and lists flag, park, stuck mark and waiting runs | `clrcmd:107-157`; `what_a_clear_lists` (`CT:157`) |
| 164 | Nothing to clear answers `already_applied` and writes nothing; otherwise one request and `ok` with its ID | `clrcmd:160-195`; `tests/cli/factory.rs:2596, 2642` |
| 165 | It takes no lock and reads no key | `BD:1570-1600`, `clrcmd:160-195` (no lock, key or session in their signatures); code only |
| 166 | Its result shows in `cleared`, a `clear:` notice and `factory status` | `clr:432-512`; `status_shows_runs_marks_backoffs_and_clears` (`status_tests.rs:520`) |
| 167 | `factory status` shows runs with counts and last result, marked tickets, backoffs, clears, told with recipients, `clone_changed` code | `status.rs:57-110`; `BD:883-904`; `status_tests.rs:520, 824`; `a_busy_status_is_rendered_as_lines_for_its_new_members` (`BDT:895`) |
| 168 | `--id` adds holder, flag, park, stuck mark, counts, runs newest first at most 50; `item_not_found` for an unknown ticket | `status.rs:210, 624-629`; `BD:1322-1370`; `status_details_a_ticket` (`status_tests.rs:856`); `status_id_gives_a_tickets_detail_and_item_not_found_otherwise` (`BDT:805`); `tests/cli/factory.rs:2222` |
| 169 | `--watch` prints on change apart from elapsed seconds until Ctrl-C | `BD:1376-1440`; `BDT:671` |
| 170 | Status, `--id`, `--watch` take no lock and write nothing | `status.rs:1-12` (doc), `BD:1476-1512`; code only |

#### D-1e: Conflicts and parked tickets

| # | Claim | Evidence |
| --- | --- | --- |
| 171 | The worktree must open, be on the ticket's branch, have no operation in progress, no index conflict, no status entry but ignored files, and contain the kept tip | `clr:920-950`; `park_ready_judges_the_worktree` (`CT:580`); `CT 789`, `CT 793`, `CT 797`, `CT 801` |
| 172 | A park made before a run has no tip; the worktree alone is judged | `clr:937-950`; `CT 805`, `CT 809` |
| 173 | Otherwise the park stays, nothing is published, `park_unresolved` is told under `clear:` | `clr:664-720`; `CT 789-801` |
| 174 | Otherwise it polls, brings in (a conflict keeps the park, `conflict`), records the tip as the resolution, publishes, removes the record, deletes the refs, removes the park, forgets the subject | `clr:711-775`; `CT 785`, `CT 813` |
| 175 | The resolution commit is the dispatcher's and recorded as the factory's | `CT 785` ("the branch was published with the operator's merge", `CT:1716`) |
| 176 | A resolution recorded after the run began is not judged again; one before is not trusted | `clr:711-718`; `CT 817`, `CT 837` |
| 177 | `ticket_closed` or `remote_branch_deleted` at the publication re-parks with that reason and keeps the refs | `clr:759-775, 789-790`; `CT 833` |
| 178 | A park for `ticket_closed` or `remote_branch_deleted` is cleared without publishing or looking at the worktree | `clr:698-704`; `CT 821`, `CT 825` |
| 179 | So is a flag, park or stuck mark of an unlisted repository | `clr:603-700`; `CT 861` |
| 180 | What the run brought in stays on the clone's branch | `clr:698-704` (nothing changes the branch); `CT 821` |

#### D-2a: The events amendment (`cli-contract.md`)

| # | Claim | Evidence |
| --- | --- | --- |
| 181 | `closed` (repository, ticket, run) | `disp:1007-1015`; `UT:258` row "closed" (`UT:81`) |
| 182 | `handed_back` (repository, ticket, run, reason) | `disp:1016-1026`; `UT:258` (`UT:93`) |
| 183 | `close_stopped` (repository, ticket, run, code) | `disp:1027-1037`; `UT:258` (`UT:106`) |
| 184 | `stuck` (repository, ticket, run, reason `max_runs` or `no_commits`) | `disp:1038-1048`; `UT:258` (`UT:119`); `RT 1356` |
| 185 | `ending_run` (worker, repository, ticket, run, cause) | `disp:1049-1061`; `UT:258` (`UT:132, 148`) |
| 186 | `backing_off` (worker, reason, until written as `at` is) | `disp:1062-1070, 1103-1106`; `UT:258` (`UT:164`) |
| 187 | `cleared` (repository, ticket, request number, cleared list in order, result) | `disp:1071-1087`; `UT:258` (`UT:176, 192`); `cleared_names_its_repository_and_the_parts_it_cleared` (`CT:680`) |
| 188 | A request finished with no clear run prints one `cleared` for its first listed repository with an empty list | `clr:184-196, 207-218, 220-255`; `CT 769`, `UT:192` row ("cleared, with none") |
| 189 | Each event has the members listed and no more | `UT:255-260` (comment and equality check of the members) |
| 190 | `run_ended`'s `end` gains `timed_out`, `stopped`, `rate_limited`, `failed:cleared`; a clear run prints `cleared` instead | `rec:217-246`; claim 116 |
| 191 | `stopping` and `stopped` gain the reasons `once` and `idle`, each with code `ok`; told to nobody | `disp:502-521, 556-575`; `UT:258` rows (`UT:208-239`), `UT:292` |
| 192 | The exit status of `factory run` is `ok` for them | `disp:556-561`; the exit status is the stopped event's code (cli-contract `factory run` row); `UT:292` |
| 193 | The subjects of `notice` gain `stuck:`, `notify:`, `handback:`, `close:`, `clear:`, `worker:`, `record:` | `NT 383-393`; claims 152 |
| 194 | No event prints in this release: no host, no run, no clear request | claim 119 |

#### D-2b: The rows amendment (`cli-contract.md`)

| # | Claim | Evidence |
| --- | --- | --- |
| 195 | `factory clear` is a new row; the catalog goes from 99 to 100 verbs | `cli-contract.md:127, 224`; `tests/cli/inventory.rs:520`; `src/bin/manyhands-cli/catalog_tests.rs:139, 186` |
| 196 | `factory run`'s row: `--once` and `--until-idle` answer `command_unavailable` with the Cycle 07 text (06b's said Cycle 06b) | `cli-contract.md:221, 1313-1319`; `BD:514-526`; `catalog.rs:121-132`; claim 108 |
| 197 | `factory stop`'s row: `--now` also asks each run to end with a grace of 60 s before the dispatcher stops | `cli-contract.md:222`; `catalog.rs:133-138`; `BDT:404`; claim 81 |
| 198 | `factory status`'s row: `--watch` and `--id` work | `cli-contract.md:223`; `BD:1476-1512`; `BDT:671, 805` |
| 199 | New status data: `runs`, `tickets`, `backoffs`, `clears`, `ticket`, `repositories[].clone_change`, `told[].recipient`, with the members listed | `BD:723-904, 918-1010`; `a_status_built_by_hand_is_published_member_by_member` (`BDT:238`); `a_populated_status_is_valid_against_the_published_schema` (`BDT:879`) |
| 200 | `--id` runs: newest first, at most 50, each with the members listed | `status.rs:210, 624-629`; `BD:854-880`; `BDT:805` |
| 201 | `--watch` ends with `ok` on Ctrl-C; a reading that is not `ok` is printed and ends it with its code; `--json` prints one envelope per line | `BD:1404-1440`; `watch_prints_on_change_until_interrupted` (`BDT:671`), `watch_ends_on_a_failed_reading` (`BDT:741`) |
| 202 | `--id` answers `invalid_id`, `item_not_found` (a missing directory or store included) | `BD:1322-1370`; `BDT:805`; `tests/cli/factory.rs:2222` |
| 203 | Status, `--id`, `--watch` take no lock and write nothing | claim 170 |
| 204 | Setup checks the host of a repository already set up: pinned asks nothing, unpinned asks and pins (`host_approval_required` when refused), another key is `host_replacement_required` | `setup.rs:736-740, 825-891`; `setup_checks_the_host_of_a_set_up_repository` (`setup_tests.rs:1379`) |
| 205 | The reason is one line naming `MANYHANDS_DATA_DIR=<factory>/data manyhands-cli host replace --repo <clone> --input <file>`; setup never replaces a pin | `setup.rs:859-868`; `setup_tests.rs:1379` (the "reason lacks" checks, "one line") |
| 206 | A set-up repository with no key selected answers `no_selected_key` | `setup.rs:834-843`; concern 3 |
| 207 | Setup checks for Ctrl-C before sending a recorded poll again and keeps the poll's row | `setup.rs:775-792`; `setup_stops_before_resending_a_recorded_poll` (`setup_tests.rs:1476`) |

#### D-3: Git workflow RFC

| # | Claim | Evidence |
| --- | --- | --- |
| 208 | The close is given T and P (remote-tracking primary with a publication remote, local primary without) in its digest | `PR:1697-1706`; `LF:146-162`; `repository/closure/mod.rs:420-428` |
| 209 | Both synchronizations never merge: they use the divergence-refusing setting and answer `merge_required` | `PR:151-205` (`refuse_divergence: true`); `repository/remote/sync.rs:7118-7122`; `TT` rows "a peer pushed the primary", "a peer pushed the ticket's branch" |
| 210 | The ticket's branch synchronization refuses any update of the clone's branch, a fast-forward included, with `external_change`, before anything is recorded or pushed | `sync.rs:6392-6416, 7261-7266`; `TT` row "a person closed the ticket" (`TT:924`, comment "must not fast-forward the clone's branch") |
| 211 | At the start, the clone's branch not T or the primary not P is `external_change`; nothing written and no request accepted for the branch, begun and ended with an answered record for the primary | `PR:715-730`; `FCT:696` (writes nothing), `FCT:729` (begun and ended); `TT:765, 785` |
| 212 | A synchronization that finds the branch or primary moved on the remote ends it with `external_change` or `merge_required` | `TT` rows "a peer pushed the ticket's branch", "a peer pushed the primary" (`TT:836, 888`) |
| 213 | After the ticket's branch synchronization the tips are checked again before the checkpoint | `PR:927-936`; `TT` rows "the ticket's branch moved during the synchronization" (`TT:858`), "only the tracking primary moved before the checkpoint" (`TT:1268`) |
| 214 | A person closed the ticket: `external_change`, `merge_required` or `ticket_closed`; a deleted published branch: `remote_branch_deleted` | `TT:924, 950` |
| 215 | A close that ends so leaves no reservation held and no operation unfinished, so the next poll is not `busy` | `TT:585-597` (`ended_before`: `unfinished: false`, `Poll::Ok`) |
| 216 | A transient stop before or after the checkpoint leaves the close unfinished; the same request and tips continue it | `PR:1734-1749`; `LF:120-126`; `TT` rows "cancelled before the checkpoint" (`TT:970`), "a key that cannot be used..." (`TT:1015`), "a transient stop after the checkpoint" (`TT:1297`) |
| 217 | After the checkpoint it merges T into P as `ticket close` does and nothing that moved | `TT:1066-1068`; `TT:1081, 1119` |
| 218 | A published primary that moved after the checkpoint stops the close for the operator (`recovery_required`), nothing merged with what moved, nothing pushed | `PR:2148-2160`; `TT` rows "the primary moved at the checkpoint hook" (`TT:1081`), "a poll brought the moved primary in" (`TT:1119`), "cancelled after the checkpoint, then the primary moved" (`TT:1171`) |
| 219 | Any other non-transient stop after the checkpoint (`push_rejected`, a cleanup stopped by a person's push) leaves the primary's closure published | `TT` row "a peer pushed the ticket's branch after the checkpoint" (`TT:1203`); `AT 1036` |
| 220 | In each of these the operation is left unfinished, no reservation held, and the dispatcher does not send it again | `TT:1053-1075` (`poll: Poll::Ok`, pinned by the fix wave's A-M-2); `PR:2148-2160`; `act.rs:644-664`; `AT 1028` |
| 221 | A close that nothing moved under closes as the dispatcher (`closed_by` and commits), publishes the primary, removes the published ticket branch | `TT` row "nothing moved" (`TT:738`, with the `closed_by` check at `TT:725-731`) |
| 222 | `ticket close` from every front end carries no tips and is unchanged | `PR:436-451`; `TT` row "no tips (control)" (`TT:1350`); `FCT:583` |
| 223 | `operation resume` of such an operation sends the close again with no tips, which merges | `src/repository/closure/lifecycle.rs:120-134`; `TT:1238`; concern 2 |

Claims cited: 223 (every row above; eight rows are "code only": 19 for the parked part, 33, 90, 105, 130, 158, 165 and 170).

## Gate Runs

- Static gates (`cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`): clean at `6c4591de` (the fix wave) and at `04fe7bb6` (the residual round), each run once by its implementer after its last code commit.
- Fast tier, AGENTS.md's command with `--no-fail-fast`, once at `04fe7bb6`, 2026-12-10 12:10 to 14:41 (2 h 31 min), under load (the library target alone took 4941 s):
  - `--lib`: 2292 passed, 2 failed, 167 filtered out (the `repository::local_sync::` skip). Each failure passed alone straight after: `factory::rails_tests::the_rails` (102 s; one row, ruling 17-6) and `repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint` (0.44 s; code and test unchanged by 06c; its two records printed alike, so they differed in a field the record's `Debug` leaves out).
  - `--bin manyhands`: 2095 passed, 4 failed: the known scheduler load flakes `attention_answer_tests::check_now_failure_becomes_attention`, `attention_tests::unlock_after_cancelled_prompt`, `entity_tests::the_stored_outcome_and_shared_copy_are_kept` and `loop_tests::user_job_waits_for_retirement` (06c changes nothing under `src/desktop/`).
  - `--bin manyhands-cli` 386 passed. Integration targets, none failed: canonical_foundation 68, cli 549, discovery_rebuild 80, drafts 51, journal_rejection 26, key_material 39, key_storage 2, local_authoring 147, mutation_bridges 168, mutation_confirmation 192, mutation_contract 53, mutation_relationships 28, mutation_replay 433, read_boundary 20, read_characterization 0 (1 ignored), read_comments 24, read_contract 74, read_credentials 25, read_items 93, read_relationships 19, read_repository 38, read_status 29, recovery_foundation_gate 52, remote_reservation 13, repository_enablement 110, session_credentials 12, shared_key_registry 39.
- The flake round (`c9037f2a`, test only, ruling 17-6), 2026-12-10: `--lib factory::rails_tests::the_rails -- --exact` passed, 27 rows (106 s); then `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` all clean at `38a13062` (only documents changed after `c9037f2a`). The fast tier is not run again: the round changed one test file, whose table ran alone.
- SSH tier, each target alone and in sequence (`devenv shell -- cargo test --all-features --locked --test <target>`), at `38a13062`, 2026-12-10 15:15 to 16:50 (1 h 35 min), all passed: ticket_closure 77 cases (6 min 47 s), document_promotion 78 (7 min 8 s), mutation_remote 811 (51 min 58 s), ssh_transport 124 (2 min 37 s), remote_observation 15 (12 s), remote_synchronization 70 (5 min 30 s), remote_merge_recovery 29 (3 min 6 s), remote_polling 88 (4 min 21 s), cli_remote 167 (13 min 20 s).
- `git merge-tree --write-tree HEAD origin/main` at `38a13062` with `origin/main` at `c21a5394` (already merged): clean, the tree is HEAD's own (`49761de5`).

## Review And Closure

- Final review, 2026-12-10: three reviews on the most capable model, one per area (ruling 17-0). A, the close with tips, the factory's close and the close action, with a security lens: 0 Critical, 1 Important, 3 Minor, 2 test findings. B, the dispatcher, store, rails and notices: 0, 1, 8. C, clears, status, setup, the CLI, schemas and the amendments: 0, 1, 12. Every deferred Minor triaged (ruling 17-1).
- Fix wave: 26 fixed (the 24 items and decisions 12 and 13), in `26cb9e1c`, `7363ba5a`, `19dce1f1` and `6c4591de`, each behaviour fix with a row red against the old code; static gates clean. Scoped re-review on the most capable model: 25 addressed, 1 not (A-M-3: the `close:` notice named `operation abandon`, which refuses a close's operation), 3 new Minor. Decision 14 and ruling 17-5; follow-on vh-2twr9 (`01M9GN6FHPJM8SAGQN6RN7WCYN`).
- Residual round (`fix-round-2.md`, R-1 to R-4), `04fe7bb6`; scoped re-review: 4 of 4 addressed, no new problem.
- Test-only round after the fast tier (`flake-round.md`, F-1 and F-2, ruling 17-6), `c9037f2a`; scoped review: spec met, quality approved, 0 Critical, 0 Important, 2 Minor, no code change (ruling 17-7).
- Review-ready 2026-12-10; closure waits for the owner's review.
- Merged with Cycle 07, 2026-12-11 (the section below): review-ready again; closure waits for the owner's review.

## Merge With Cycle 07

- 2026-12-11. Cycle 07 (vh-pwd36) merged to main first (`add81c63`; main then moved documents-only to `b669db57`). The owner asked this branch to carry the merge: the checklist in Cycle 07's execution ledger (the paragraph that begins "Merge with Cycle 06c"), items 1 to 9, with item 8 decided as "Not reached" (Owner Decisions In Execution, 2026-12-11). The brief and the report were `merge-brief.md` and `merge-report.md` in the plan's workspace.
- Commits:
  - `cbb21a59` is the merge. 22 files conflicted, and each was resolved by keeping both sides. The commit also holds items 1, 3, 4 and 6 and the `DATA_ROOTS` count.
  - `0ccac8cd`: item 5 (`--once` and `--until-idle` run).
  - `320e9c8e`: item 8.
  - `6d4bedc9`: items 4, 7 and 9.
  - `2f8b714d`: main's documents-only move.
  - `f3d4670d`: ruling M-3.
  - `e819a740`: ruling M-4 and the review's M-1.
  - `afb17e7b`: the review's M-2 to M-8.
  - `0e7583be`: the re-review's N-1 to N-4.
  - `604693ef`: the text round's N-5 (an RFC sentence).
- Rulings:
  - Ruling M-1: `status_with_harnesses` keeps Cycle 07's signature and reads the clock itself; `status_of` takes both `now` and the harness set — nothing in it needs an injected `now`, and Cycle 07's rows call it as written — cost if wrong: a one-line change of signature.
  - Ruling M-2: this Cycle's `rails` migration, not yet released, writes `reached_host` 0 for an old run that ended `failed:harness_failed` — decision 15 holds for runs from before the migration too, and no store has run the migration yet — cost if wrong: none for stored data.
  - Ruling M-3: `last_run` no longer counts `failed:harness_failed`, so such a run does not move the factory conditions' baseline — Cycle 07's R-17 says the harness never ran, and a failure to start never moved the baseline — cost if wrong: after the host's backoff, a ticket whose harness failed is chosen again for the same comment or change.
  - Ruling M-4 (the merge review's I-1): `recorded_end` keeps the host's end when that end did not reach the host, and the `ending` column keeps the dispatcher's ending — otherwise a run that a timeout or `stop --now` ended during Cycle 07's `prepare` would be charged as `timed_out` or `stopped`, against decision 15; the restart path already records such a run as not reached — cost if wrong: such a run shows `failed:prepare_failed` and counts toward the host's backoff (Cycle 07's R-24 cost), where a stop was meant.
- Named edits, under the owner's go-ahead for the merge (2026-12-11):
  - E-21: `rails_tests::the_ends_write_reached_host`, row `failed:harness_failed`: reached `true` becomes `false` (item 8).
  - E-22: `records_tests::the_rails_migration_upgrades_cycle_06bs_store`, the `failed:harness_failed` row and its doc: the migrated `reached_host` 1 becomes 0 (item 8, ruling M-2).
  - E-23: `records_tests::counts_follow_the_rules`, row `failed:harness_failed`: a counted run becomes an uncounted one (item 8).
  - E-24: `rails_tests::the_rails`, the new row `two_harness_failures` (item 8).
  - E-25: the harness argument added to the calls of `status_of` in `status_tests` (5) and of `survey_at` in `notices_tests` (1) (item 4).
  - E-26: CLI `dispatcher_tests::run_refuses_before_the_lock_in_order_and_creates_nothing`: the `--once` and `--until-idle` refusal rows are removed, and the new test `once_and_until_idle_reach_the_librarys_until_and_are_not_refused` replaces them (item 5).
  - E-27: `tests/cli/factory.rs`: `factory_run_once_is_not_available_yet`, `factory_run_until_idle_is_not_available_yet` and their helper removed (item 5).
  - E-28: `tests/mutation_contract.rs`: the reason for `command_unavailable`, and `DATA_ROOTS` 93 becomes 94 (items 5 and 7).
  - E-29: `tests/cli/inventory.rs::the_catalog_and_the_rfc_taxonomies_name_the_same_verbs`: 100 becomes 101 (item 7).
  - E-30: `tests/cli/exits.rs` and `tests/cli/collaboration_exits.rs`: the reasons and doc comment of `command_unavailable`, text only (item 9).
  - E-31: CLI `dispatcher_tests::status_and_a_dry_run_show_harness_unavailable_for_a_harness_the_file_does_not_name` also reads the first reading of `status --watch` (item 4).
  - E-32: `help_root.json`: the "Arrives with Cycle 07" sentence is removed from the summaries of `--once` and `--until-idle` (item 5).
  - E-33: `choose_tests::a_ticket_with_an_unended_run_is_not_chosen`, the "failed in the harness" row and the comment under it: `(false, false)` becomes `(true, true)` (ruling M-3).
  - E-34: `rails_tests::stuck_and_the_baseline_follow_the_ends`, ruling 3-2's table: `failed:harness_failed` no longer moves the baseline (ruling M-3).
  - E-35: `rails_tests::the_rails`, the new row `a_timeout_during_prepare` (ruling M-4).
  - E-36: `run_tests`, the new test host `HostKind::PatientPrepare` (ruling M-4).
  - E-37: CLI `dispatcher_tests::a_refusing_sandbox_answers_sandbox_unavailable_before_the_lock`: rows for `--once` and `--until-idle` added (review M-8).
  - E-38: doc comments only, with no expectation changed: `run_tests::a_host_that_fails`, `a_pack_out_that_fails`, `HarnessEnd::Failed` and the new CLI test (review M-6 and M-8).
  - E-39: CLI `dispatcher_tests::a_refusing_sandbox_answers_sandbox_unavailable_before_the_lock`: the rows for `--once` and `--until-idle` also assert that nothing is created (re-review N-4).
- These earlier entries are superseded by the merge and kept as written:
  - ruling 10-6, where it says production has no host before Cycle 07;
  - D-1a's claims 4 and 6, and D-1b's claims 64, 67 and 108;
  - D-2a's claim 194 and D-2b's claim 196;
  - Task 12's note on the texts that name Cycle 07.
- Review: one review on the most capable model, of the merge commit as a remerge diff and of the commits after it.
  - Spec met on items 1 to 9 and on ruling M-3. Quality approved with fixes: 0 Critical, 1 Important (I-1, ruling M-4), 10 Minor.
  - M-1 to M-8 were fixed in fix round 2. M-9, the managed documents, was done by the controller: the Cycle document and the design. The one sentence of Cycle 07's Cycle document that this branch makes false (the Known Limit "No timeout yet") is corrected after the close, with the other promotions. M-10, this Cycle's SSH case against Cycle 07's `prepare_worker` and `pack_worker`, was run.
  - Fix round 2's scoped re-review on the most capable model: I-1 and M-1 to M-8 addressed; 0 Critical, 0 Important, 4 new Minor (N-1 to N-4: two comments that stated the old rule, a missing note on the `stop --now` paragraph, an undocumented limit for a `prepare` that always outlasts the timeout, and two rows that did not assert that nothing is created).
  - The text round `0e7583be` fixed all four. Its scoped re-review: N-1 to N-4 addressed; 0 Critical, 0 Important, 1 new Minor (N-5: the `stop --now` note said such a run counts for nothing, where it counts toward the host's backoff). N-5 was fixed by the controller with the reviewer's wording, in `604693ef`, an RFC sentence only.
- Gate runs at `afb17e7b`, the owner's narrower set (decision 16), 2026-12-11, 05:32 to 07:03, all through Devenv:
  - The static gates (fmt, check, clippy `-D warnings`): clean.
  - `--lib factory::`: 229 passed (17 min).
  - `--bin manyhands-cli`: 394 passed.
  - `--test cli`: 551 passed.
  - `--test mutation_contract`: 53 passed.
  - `--test read_contract`: 74 passed.
  - `--test remote_polling factory_publishes_and_closes_over_ssh -- --exact`: 1 SSH case passed (the review's M-10).
  - `--test mutation_remote`: 811 SSH cases passed (52 min).
  - `--test cli_remote`: 167 SSH cases passed (13.5 min).
  - An earlier run at `f3d4670d` passed the static gates and `--lib factory::` (229) before the review's fixes, and was stopped there.
  - The text round `0e7583be` changed comments, RFC text and one CLI test. That test passed by exact name, and fmt and clippy were clean. The set was not run again.
