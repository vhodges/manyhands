---
id: 01M9EESQ6H3GSYV4ZNS4WB0FCH
title: 'Wave 07 Cycle 06c Design: Closing, Notices, Rails And Operating Commands'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06c Design: Closing, Notices, Rails And Operating Commands

Ticket: vh-0z35y (`01M9BTJTH2JDEB6X5H54W11P45`). Cycle document: [Cycle 06c](../Cycles/wave-07-cycle-06c-closing-notices-and-rails.md). Plan: [Cycle 06c implementation plan](2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-implementation.md).

Status: **draft**, revision 1, 2026-12-09. Not yet reviewed or approved.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-15 are built: the library calls the close and the dispatcher gain, the store's fourth migration, the modules under `src/factory/`, the CLI's `factory clear` and its `status` members, and the tests. The Cycle document governs where the two differ. The CLI changes are `factory clear` (new), `factory status --id` and `--watch` and `factory stop --now` (now working), new members in `factory status`'s data, new `factory run` events, and messages that name Cycle 07 instead of Cycle 06b. No result code is added. `ticket close` and every other verb answer as before.

## Conventions

- "K-n" is the Cycle document's Required Contract, "decision n" its Product-Owner Decisions, "A-n" its acceptance rows. "C06b K-n" is Cycle 06b's contract and "C06b obligation n" its obligation on this Cycle; "C05 obligation 7" is Cycle 05's.
- "F-n" is a Baseline Fact, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading could not settle.
- Paths are relative to the repository root. Line numbers are at `fb503ec0` (the ticket branch after merging origin/main `88d0d891`); Task 0 checks them again.

## Baseline Facts

F-1. **The close's two entry points.** `RepositoryService::preview_ticket_closure` (`src/repository/closure/mod.rs:663`) previews with no lease and no network; `close_ticket` (`:686`) confirms a `CloseTicketRequest { root, operation_id, item_id, expected, approval, confirmed_identity }` (`:406`) through the lifecycle runner `promote_inner` (`src/repository/promotion/run.rs:566`). `close_ticket_observed` (`mod.rs:721`) is `pub(super)`. `CloseTicketRequest` is built by struct literal in 26 places.

F-2. **The consent digest binds no commit with a remote.** The direct close's expectation (`closure/observe.rs:2124-2145`) binds the local primary and ticket tips only when there is no remote (`promotion/observe.rs:1411-1421`); `remote_digest_excludes_moving_oids` (`closure/observe_tests.rs:1277`) pins it.

F-3. **Where the runner checks.** Under its consent lease, `promote_inner` revalidates the preview and compares its expectation with the request's (`run.rs:689-700`), and a refusal there is written by `refuse_record` with nothing else written (`:718-727`). It then drops the lease and, with a remote, runs a context child (`context_step`, `:1441`), an ordinary synchronization of the ticket's branch with `SynchronizationSettings::default()` (`src/repository/remote/sync.rs:6376-6390`), which merges divergence. `prepare_integration_for` (`src/repository/promotion/integrate.rs:110`) then requires, under a new lease, the local primary and the ticket branch to equal the record's (`:176-180`), revalidates and compares the preview's tips and expectation (`:200-207`), and takes the base as the remote-tracking primary with a remote (`:210-213`). The checkpoint's `pre_integration` (`src/repository/closure/checkpoint.rs:786`) answers `primary_advanced` when the ticket's branch does not hold the base (`:816-823`). The merge is written at `run.rs:982`.

F-4. **The close always synchronizes with a remote.** A direct close's observation sets `needs_context_child` when there is a publication remote and the ticket's branch is not contained in the base (`closure/observe.rs:1390`).

F-5. **Refusing divergence.** `SynchronizationSettings { refuse_divergence }` (`remote/sync.rs:346-354`): "Never merge. A target whose local and remote history have diverged is `MergeRequired`, before anything of a merge is prepared". Cycle 06b's `factory_item_sync` (`src/repository/mutation/execute.rs:75`) sets it.

F-6. **Codes of a moved close.** The lifecycle binding answers the runner's `ExternalChange`, `ReconfirmationRequired` and `PrimaryAdvanced` all as `external_change` (`src/repository/mutation/bind/lifecycle.rs:2514`).

F-7. **The approval check.** `approval_check(repository, &ApprovalInput { ticket, remote, tip, primary, workflow, records })` (`src/factory/approval.rs:165`, `:42`) answers `ApprovalHolds { approval, approver }` or `ApprovalVoid { step, reason, commit, path }`; the records are the trait `FactoryRecords` (`:31`), which `RecordsSnapshot::load(store, source)` implements (`src/factory/records.rs:1926`, `:1937`). Nothing outside tests calls either. `History::read` voids as `behind_published` when the published ticket branch is not reachable from `tip` (`approval.rs:588-614`).

F-8. **The publisher.** `trait Publisher: Polls` has `sync` and `cancel` (`src/factory/dispatcher.rs:101`), implemented by `ServicePolls` (`:61`) over `factory_item_sync` with the session's credentials.

F-9. **After a publication.** `finish_published` (`src/factory/run/passed.rs:225`) forgets the run's waits and advances to `letting_go` with outcome `published`; no status is read and no action runs. `Workflow::action_for` (`src/factory/workflow.rs:86`) has no caller outside tests; `Action` is `Close | Notify` (`:29`); `QueueDefinition { name, owner }` (`:57`). No test workflow in `run_tests.rs` or `end_to_end_tests.rs` defines `actions`.

F-10. **Letting go.** `let_go` (`src/factory/run/after.rs:699`) polls, releases the hold of a closed ticket, and lets go "always" for a `release` run, a flagged ticket, a run that did not start or a worker no longer listed; otherwise it asks whether the ticket still matches the agent's `take` and keeps a matching ticket held. Letting go removes and publishes the worker record and releases the hold (`release_hold`, `:631`).

F-11. **The run's tables.** Migration `runs` (`src/factory/store.rs:599-622`) has `run_progress` with CHECK constraints on `kind` (`run`, `release`), `step` (the eleven steps) and `outcome` (five), an unconstrained `ended`, and `run_owed` with a CHECK on `kind` (`sync`, `worker_record`, `bring_in`). `MIGRATIONS` has three entries (`:624`). `ticket_state` (Cycle 06's `dispatcher` migration) has `flagged`, `parked` and `stuck` as text; nothing writes `stuck` and nothing clears a flag or park (`TicketChange`, `records.rs:364`, has `Hold`, `Release`, `Flag`, `Park`); choosing skips a ticket that is flagged, parked or stuck (`src/factory/choose.rs:78`).

F-12. **Told once.** `notices_told(subject PRIMARY KEY, reason, told_at)`; `told`, `tell`, `untell`, `told_all` (`records.rs:1664-1718`). `deliver` (`dispatcher.rs:1922`) skips a subject told with the same reason and records it told when sent or logged; every notice's recipient is `config.operator` (`:1946`). `tell` (`:1755`) gathers skips, pauses, polls, the runs' waits and every flag and park the store holds, then delivers each in turn with no check between; each may run for `NOTICE_LIMIT` (30 s, `:48`).

F-13. **Stopping.** `StopKind::StopNow` is stored (`records.rs:70`) but taken as any stop: `take_stop_requests` (`:1622`) marks each taken and `wait` (`dispatcher.rs:1995`) answers `StopReason::Request`. With runs at `running`, `run` (`:2038`) drains, waiting with `&|| false`, so a further stop or Ctrl-C does not shorten it. Stop requests made before the dispatcher started are ignored.

F-14. **The host.** `trait WorkerRun { fn finished(&mut self) -> Option<RunEnd>; }` (`src/factory/worker.rs:175`) and `trait WorkerHost { start, pack_out }` (`:182`); `RunEnd` is `Exited(i32) | Failed(HostFailure)` (`:165`). Implementations: `ScriptedRun`, `TestHost`, `SlowHost` (`worker.rs`, test-only) and `NeverEnds`, `EndlessHost`, `RefusingHost`, `HookedRun`, `SpyHost` (`run_tests.rs:888-955`). The dispatcher asks each live run `finished()` at every one-second step (`dispatcher.rs:2016`). `window_began` is set when a run reaches `started` (`run.rs:1448`).

F-15. **The configuration.** Top-level keys `operator`, `notify`, `poll_interval_seconds`, `repository`, `agents` (`src/factory/config.rs:282-289`); any other is `unknown_key`. `ConfigProblemCode` has 20 codes (`:132`), among them `wrong_type` and `out_of_range`. `FactoryConfig` (`:61`) is built by struct literal in `config_tests.rs:70` and `:94` and in the helpers `dispatcher_tests.rs:516`, `choose_tests.rs:229` and `pause_tests.rs:32`.

F-16. **Status.** `status(directory, lock, probe)` (`src/factory/status.rs:108`) returns `FactoryStatus` (`:48`): the directory, the dispatcher, problems, repositories, others, workers, paused and told; no runs and no marks. The CLI's `FactoryStatusDto` (`src/bin/manyhands-cli/dispatcher.rs:789`) mirrors it; `schemas/v1/factory_status.schema.json` is closed with 14 required members; the golden is `tests/fixtures/cli_v1/factory_status.json`.

F-17. **The CLI's factory verbs** are `approve`, `setup`, `run`, `stop`, `status` (`src/bin/manyhands-cli/catalog.rs:1514-1561`). `--once` and `--until-idle` refuse at `dispatcher.rs:532` and `--watch` and `--id` at `:997`, each "arrives with Cycle 06b"; `factory stop --now` stops as `stop` does (`:708-731`). The texts that promise Cycle 06b are at `catalog.rs:125, 131, 137, 143, 149`; `src/bin/manyhands-cli/dispatcher.rs:532, 980, 997` and `factory_stop`; `docs/RFC/cli-contract.md:219-221`; `schemas/v1/factory_stop.schema.json:17`; `tests/fixtures/cli_v1/help_root.json:3069, 3075, 3090, 3105, 3111`; `tests/cli/factory.rs:2231, 2365, 2389`; `tests/cli/exits.rs:29`; `tests/mutation_contract.rs:1919`; `tests/cli/collaboration_exits.rs:1019, 1311`; `src/bin/manyhands-cli/dispatcher_tests.rs:556, 899, 906`; and the library's comments `src/factory/store.rs:30, 594`, `run_tests.rs:3842, 5702`, `run/after.rs:326`. `docs/RFC/cli-contract.md:1303-1307` still says no command answers `command_unavailable`.

F-18. **The carried findings hold.** (1) `dispatcher.rs:1622-1631` turns a recording's Git error into an `error` event and leaves the repository out, every tick, with no notice; `recorded` (`run.rs:334-352`) ignores every error but the store's. (2) `factory setup` returns for a set-up repository before its host step (`src/factory/setup.rs:736-740`). (3) `CloneState::Changed` holds `"<code>: <reason>"` (`setup.rs:937`) and only its kind is read (`src/factory/pause.rs:288`). (4) F-12. (5) Setup's step 6 resends a recorded poll with no `cancelled()` check (`setup.rs:830-850`). (7) `docs/RFC/implementation-queues.md:218` says `unreadable` applies whenever the governing repository's clone is skipped; `pause.rs:205-216` applies it for `clone_missing`, `not_registered` and `clone_changed` (Cycle 06's ruling 4-4).

F-19. **The run's environment** (`RunEnv`, `run.rs:146`) carries the tick's approved workflows by repository name, the host, the publisher, the lock and the live runs. Owed writes are written with `owe` before they are sent and marked with `paid` (`run.rs:1104-1116`); `pay_owed` (`:1182`) sends every unpaid one again before any poll.

F-20. **Test support.** `RunWorld` (`src/factory/run_tests.rs:79`) joins Cycle 06b's publication seam (`redirect`, `src/repository/transport/local_remote.rs:32`, test-only and thread-local) to a dispatcher's clone and a selected key; `drive` (`:1108`) runs ticks. `implement_refuse_and_park` (`src/factory/end_to_end_tests.rs:193`) is the end-to-end library test. Cycle 06's SSH case is `factory_setup_and_first_poll` (`tests/remote_polling.rs:3512`). The test hosts and `FakeHarness` are `cfg(test)`; `WorkerHost`, `WorkerRun`, `Harness`, `prepare_worker` and `pack_worker` are public (`src/factory/mod.rs:115-117`), and `Dispatcher::with_host` is public (`dispatcher.rs:1095`).

F-21. **Events.** `EventKind` (`dispatcher.rs:526`) names each event by a closed string (`:672-677`); no test outside the library pins the list.

## Part A: The Close With Expected Tips (`src/repository/closure/`, `src/repository/promotion/`, `src/repository/remote/sync.rs`)

`pub struct ClosureTips { pub context: Oid, pub published_primary: Oid }` beside `CloseTicketRequest` in `closure/mod.rs`, and `pub(crate) fn close_ticket_expecting<P: SessionCredentialProvider>(&self, request: CloseTicketRequest, tips: ClosureTips, session: &mut SessionCredentials<P>) -> Result<TicketClosureResult, TicketClosureError>` beside `close_ticket` (R-1). It calls the same runner with the tips in the lifecycle request (R-2); every other caller passes none.

With tips, the runner:

1. In the consent block (F-3), after the expectation compares equal: the refusal `external_change`, by `refuse_record`, when `preview.context_oid() != tips.context`, or when the published primary (`tracking_primary()` with a publication remote, `primary_oid()` without) is not `tips.published_primary`.
2. Runs its context child with `refuse_divergence` (F-5): `synchronize_promotion_child_observed` takes the settings from the request. A child that answers `merge_required` stops the close as a refusal before the checkpoint: the record is answered `external_change`, nothing else is written, and no operation is left unfinished (U-1, the design checkpoint of Task 1).
3. In `prepare_integration_for`, after the context child, under the integration lease and before the checkpoint: `external_change`, answered as step 2's, when the synchronized ticket branch is not `tips.context` or the base (`:210-213`) is not `tips.published_primary`.

Without tips nothing changes (A-1's last row and the existing closure tests). The refusals reach the binding as `ExternalChange` (F-6).

## Part B: The Factory's Close (`src/repository/mutation/execute.rs`, `bind/lifecycle_verb.rs`; `src/factory/dispatcher.rs`)

`pub(crate) fn factory_ticket_close<P: SessionCredentialProvider>(&self, request_id: RequestId, root: &Path, ticket: &ItemId, tips: ClosureTips, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>` beside `factory_item_sync` (F-5), through the request boundary with the command `ticket close` (R-4): a request ID it has answered returns the stored answer, and one it has begun continues. It previews (`preview_ticket_closure`), answers `external_change` with nothing written when the preview's `context_oid` is not `tips.context`, and otherwise confirms the preview's expectation with `close_ticket_expecting` and a new operation ID recorded with the request. `Publisher` gains `fn close(&mut self, root: &Path, ticket: &ItemId, tips: ClosureTips, request: &RequestId) -> ResultCode`, which `ServicePolls` implements with it; the test publishers implement it too.

## Part C: The Store (`src/factory/store.rs`, `src/factory/records.rs`)

Migration `rails`, the fourth in `MIGRATIONS`, in one transaction:

- Rebuilds `run_progress` with `kind` in (`run`, `release`, `clear`), `step` adding `acting` and `clearing`, `outcome` adding `cleared`, and two new columns: `action` (text JSON `{"action": "close" | "notify", "result": null | "notified" | "closed" | "closed_elsewhere" | "handed_back" | "close_stopped", "reason": null | text}`) and `ending` (`timed_out` or `stopped`, CHECK). Rows are copied with the new columns null.
- Rebuilds `run_owed` with `kind` adding `close`.
- Rebuilds `notices_told` with `recipient TEXT NOT NULL`, primary key `(subject, recipient)`; Cycle 06's and 06b's rows become `recipient = 'operator'` (R-10).
- Adds `notice_outbox(subject, recipient, source, ticket, reason, detail, created_at, PRIMARY KEY (subject, recipient))`, `clear_requests(id INTEGER PRIMARY KEY, source, ticket, requested_at, taken_at, result)`, `ticket_counts(source, ticket, counted_after INTEGER NOT NULL, PRIMARY KEY (source, ticket))` and `park_resolutions(source, ticket, run, tip, resolved_at)`.

Records: `RunStep::{Acting, Clearing}`, `RunKind::Clear`, `RunOutcome::Cleared`, `OwedKind::Close`, `RunEnded::{TimedOut, Stopped, RateLimited}` (texts `timed_out`, `stopped`, `rate_limited`); `RunProgress` gains `action: Option<RunAction>` and `ending: Option<Ending>`; `StepChange` gains `action`, `ending` and `notices: Vec<OwedNotice>` (written in the step's transaction); `TicketChange` gains `Stuck(TicketStuck { run, reason })`, `Unflag`, `Unpark`, `Unstick { counted_after }`. New calls: `told_to(subject, recipient)`, `tell_to(subject, recipient, reason, at)`, `untell_all(subject)`, `owed_notices()`, `notice_told(subject, recipient)` (deletes the outbox row), `request_clear(source, ticket, at)`, `take_clear_requests()`, `finish_clear(id, result)`, `pending_clears()`, `counts(source, ticket) -> TicketCounts { runs, no_commit_in_a_row, counted_after }`, `backoffs(now, backoff) -> Vec<(String, OffsetDateTime)>`, `ticket_runs(source, ticket, limit)`, `find_ticket(ticket) -> Vec<RepositoryUrl>` and `resolve_park(source, ticket, run, tip, at)`. `told_all` keeps answering the operator's rows only (R-10).

## Part D: The Rails' Settings, Ending A Run, A Rate-Limited End (`src/factory/config.rs`, `src/factory/worker.rs`)

`FactoryConfig` gains `rails: Rails { run_timeout: Duration, max_runs: u32, rate_limit_backoff: Duration }`, `Rails::default()` being 180 minutes, 15 and 30 minutes. The parser reads `run_timeout_minutes` (1 to 1440), `max_runs` (1 to 1000) and `rate_limit_backoff_minutes` (1 to 1440) as `poll_interval_seconds` is read, with `wrong_type` and `out_of_range`; `CONFIG_TEMPLATE` gains a commented example of each, after `poll_interval_seconds`.

`WorkerRun` gains `fn end(&mut self, grace: Duration);` (required, so no host can leave it out): "Ask the host to end the run's harness now: `SIGTERM`, then `SIGKILL` once `grace` has passed. Never blocks; the host then packs out as after any run, and `finished` reports the end. Ending a run that has ended does nothing." `RunEnd` gains `RateLimited`: "The harness's rate limit ended the run; the host packed out." The test hosts implement `end` by making `finished` answer `Exited(143)` at its next asking, and `TestHost` can be told to end `RateLimited`. `pub const END_GRACE: Duration = Duration::from_secs(60)` in `dispatcher.rs`.

## Part E: Notices To People (`src/factory/dispatcher.rs`, new `src/factory/recipients.rs`)

`fn person(service, survey_or_env, repository, ticket) -> String`: the ticket's `assignee` from the published index (`show_item`, as `labels` reads the slug and title), else the `owner` of its `queue` in the repository's approved workflow, else the operator; a value that is not a valid identity is passed over (R-9). `Telling` gains `to: Audience` (`Operator`, `Person`, `PersonAndOperator`), resolved at delivery into recipients, each `Recipient { key, identity }` with key `operator` or `person:<identity>`, a person equal to the operator dropped. `deliver` tells each recipient not told the reason (`told_to`), with `Notice.recipient` the identity, and records it (`tell_to`); an outbox notice is deleted once all its recipients are told.

`tell` adds: `stuck:` subjects from `marked_tickets`, told to `PersonAndOperator` as flags and parks now are; the outbox's notices (`owed_notices`); `record:` (Part K). Before each delivery it checks, in order, the time spent on notices this tick against `NOTICE_BUDGET` (60 s of the dispatcher's clock), the stop requests (taken into the dispatcher's pending stop, so none is lost), the lock and the interrupt the tick was given (R-12); any of them ends the telling for this tick. The tick takes `interrupted` from `run` for that.

## Part F: Actions After A Run And The Close Action (`src/factory/run/passed.rs`, new `src/factory/run/act.rs`, `src/factory/run/after.rs`)

`finish_published` reads the ticket's status from its file at the published branch tip (R-7) and `env.workflows[repo].action_for(status)` (R-8). No workflow for the repository: the run waits at `published` under `run:` with `workflow_missing`. No action: as now. An action: one transaction advances to `acting` with `action = { action, result: null }`, then `act` runs.

`act(env, run, report)` (also `advance`'s arm for `Acting`):

- `notify`: one transaction records `result = notified`, an outbox notice `notify:<repository>:<ticket>:<run>` to the person with reason `notify` and the detail "`<ticket>` is at `<status>`", and advances to `letting_go`.
- `close`, with no owed close: `poll_run`; then, at most Cycle 06b's sendings in a tick (C06b K-12), `bring_in` the published ticket branch and the published primary and `publish` with the factory's synchronization until the clone's ticket branch equals its published copy and contains the published primary; a step that waits leaves the run at `acting` (R-6). Then T and P (R-6), `preview_ticket_closure` (an `already_closed` or closed ticket: `closed_elsewhere`), and `approval_check` with `RecordsSnapshot::load` (R-5). A void: one transaction records `result = handed_back` with the void's reason, an outbox notice `handback:` to the person with that reason and the detail naming the step, and advances to `letting_go`. A hold: `owe(run, OwedKind::Close, request, { "ticket", "context", "published_primary" })`, then `send_close`.
- `close`, with an unpaid owed close: `send_close` under its recorded request and arguments; `pay_owed` does the same before the tick's polls.
- `send_close` calls `env.publisher.close(...)` and applies K-13's table: `paid` and the result in one transaction with the step's next move, an outbox notice where the table says so, and the event `closed`, `handed_back` or `close_stopped`.

`let_go`'s "always" (F-10) adds a run whose action's result is `notified` or `handed_back` and a ticket the run made stuck (Part G).

## Part G: The Rails And `stop --now` (new `src/factory/rails.rs`; `src/factory/run.rs`, `run/after.rs`, `dispatcher.rs`, `choose.rs`)

- **Ending.** `fn end_run(env, run, live, cause, report)`: when the run's `ending` is none, one transaction sets `ending = cause`, then `live.end(END_GRACE)` and the event `ending_run`. When the host reports the end, a run with an `ending` records `ended = TimedOut` or `Stopped` (R-15); at restart, a run at `started` or `running` with an `ending` ends with it instead of `interrupted`.
- **Timeout.** In `running` (`after.rs:68`) and at each `wait` step: a run whose `window_began + rails.run_timeout <= clock.now()` is ended with `timed_out` (R-14).
- **`stop --now`.** `take_stop_requests` answers the kinds; any `StopNow` ends every run at `running` with `stopped`, at a tick, at a `wait` step and while draining; the stop then drains as `stop` (F-13).
- **Rate limit.** `RunEnd::RateLimited` records `ended = RateLimited` and the run goes on as one that exited (R-16).
- **Counting and stuck.** `fn stuck(store, rails, source, ticket) -> Option<&'static str>` from `counts`: `max_runs` when the counted runs reach `rails.max_runs`, else `no_commits` when the last two counted runs made no commit (K-8). `let_go` of a run of kind `run` asks it first; a stuck ticket is marked (`TicketChange::Stuck`) in the transaction that lets go, and let go always (R-17).
- **Backoff.** The survey reads `backoffs(now, rails.rate_limit_backoff)` (R-18); a worker in backoff chooses nothing and begins no run, and keeps its hold; `factory status` lists it; the event `backing_off` is printed once per run that ended `rate_limited`.

## Part H: `factory clear` (`src/bin/manyhands-cli/`; new `src/factory/clear.rs`, new `src/factory/run/clear.rs`)

- **The verb.** Catalog entry `factory clear` with the option `--id <ticket>` (required), `repo: Some(Refused)`, a read; schema `schemas/v1/factory_clear.schema.json` with data `{ ticket, repository, clears: [ "flag" | "park" | "stuck" | "run" ], request, dispatcher_running }`; help, inventory and contract rows. The handler calls the library's `request_clear(directory, ticket, now, probe) -> Result<ClearRequested, ClearRefusal>`: no factory directory is `invalid_path`; `find_ticket` finds no repository is `item_not_found`; nothing to clear is `already_applied` (R-31); otherwise `request_clear` writes the row. It takes no lock and no key (R-20).
- **Taking requests.** In the tick, after `pay_owed` and the polls and before the choices: `take_clear_requests` (all untaken, whatever their time, R-21); for each, unless the ticket has an unended run of kind `clear`, `start_run(source, ticket, agent, worker, RunKind::Clear, now)` at step `clearing` (R-22), then `clearing`.
- **`clearing`** (idempotent parts, in order; a part that waits leaves the run at `clearing`): (1) each unended run of kind `run` of the ticket not at `started` or `running` ends `failed:cleared` with outcome `no_change`, its refs deleted and its hold released; (2) a flag: `delete_run_refs` of its run, `Unflag`; (3) a park: `park_ready(worktree)` (R-23), else the request's result is `park_unresolved` with an outbox notice `clear:` to the operator and the run ends; then `bring_in` the published branches (a conflict: result `conflict`, the same notice, the run ends), `resolve_park` with the branch tip (R-24), `publish`, `clear_record` and `publish`, `delete_run_refs`, `Unpark`; (4) a stuck mark: `Unstick { counted_after: the ticket's latest run }`; (5) `untell_all` of the ticket's `flag:`, `park:`, `stuck:` and `run:` subjects; then the run ends with outcome `cleared`, `finish_clear(request, result)` and the event `cleared`.

## Part I: `factory status` (`src/factory/status.rs`; `src/bin/manyhands-cli/dispatcher.rs`; `schemas/v1/factory_status.schema.json`)

`FactoryStatus` gains `runs: Vec<RunStatus>`, `tickets: Vec<TicketStatus>`, `backoffs: Vec<BackoffStatus>`, `clears: Vec<ClearStatus>` and `ticket: Option<TicketDetail>`, and `RepositoryStatus` gains `clone_change: Option<String>` (the code before the first `": "`, Part K). `status_of(directory, lock, probe, ticket: Option<&ItemId>, now: OffsetDateTime)` fills `ticket` and measures elapsed times from `now`; `status` stays as it is and calls it with none and the system clock. The DTO, the schema (five new required members, `clone_change` on each repository) and the human lines (`run`, `ticket`, `backoff`, `clear` lines, and a `detail` block for `--id`) follow. `--id` of a ticket the store does not hold answers `item_not_found`.

`--watch` is the CLI's: `fn watch(read: &mut dyn FnMut() -> Output, sleep: &mut dyn FnMut(Duration), interrupted: &dyn Fn() -> bool, out: &mut dyn Write) -> Output` prints the first reading, then reads every second and prints each reading whose rendered text differs from the last printed, until `interrupted()`, which ends with `ok` (R-25). A reading that is not `ok` is printed and ends the watch with its code.

## Part J: `--once`, `--until-idle` And The Texts (`src/factory/dispatcher.rs`; the CLI; the RFC)

`Dispatcher::until(self, Until) -> Self` with `Until::{Stopped, OneRun, Idle}` (default `Stopped`), so `DispatcherOptions` keeps its members. `OneRun`: after the first run of kind `run` this dispatcher began, no other run begins, and `run` stops with `StopReason::Once` once that run has ended (R-27). `Idle`: `run` stops with `StopReason::Idle` at the end of a tick with no unended run, no pending clear and no worker whose choice took a ticket. `StopReason::{Once, Idle}`: `as_str` `once` and `idle`, code `ok`, not told. The CLI's `--once` and `--until-idle` messages become "factory run --once arrives with Cycle 07, which gives the factory its worker host." (and the same for `--until-idle`); every text F-17 lists is rewritten.

## Events (K-15) (`src/factory/dispatcher.rs`)

New `EventKind` variants, each written as one line and, with `--json`, one object whose `event` is the name given: `Closed { repository, ticket, run }` (`closed`); `HandedBack { repository, ticket, run, reason }` (`handed_back`); `CloseStopped { repository, ticket, run, code }` (`close_stopped`); `Stuck { repository, ticket, run, reason }` (`stuck`); `EndingRun { worker, repository, ticket, run, cause }` (`ending_run`, `cause` `timed_out` or `stopped`); `BackingOff { worker, until }` (`backing_off`); `Cleared { repository, ticket, request, cleared, result }` (`cleared`, `cleared` the list of what was cleared). `Stopping` and `Stopped` carry the new reasons `once` and `idle`.

## Part K: The Carried Findings (`src/factory/dispatcher.rs`, `run.rs`, `setup.rs`, `status.rs`)

1. `Dispatcher` keeps `record_failures: HashMap<String, u32>` by repository; a recording's Git error at the tick (`:1622-1631`) or in `recorded` (`run.rs:334-352`, which now reports it) counts one; at two in a row the operator is told under `record:<repository>` with `record_failed`; a successful recording resets the count and forgets the subject (R-28).
2. Setup's step 4 runs for a set-up repository too, before `prune` (R-29): an unpinned host asks for consent as for a new repository; another key answers `host_replacement_required` with a message naming the replacement command in the factory's data (U-3).
3. `clone_change` (Part I).
4. Part E's budget and checks.
5. Setup's step 6 checks `steps.cancelled()` before it resends a recorded poll, and stops with the row kept.
7. The RFC's pause list is amended (D-1).

## Testing

All new tests are library unit tests or non-SSH CLI tests, but for one SSH case, as AGENTS.md's Testing Strategy has it. Tests that need the library's own times use the wall clock and drive `tick` directly (Cycle 06b's R-29 and ruling 12-1); the rails take the dispatcher's injected clock.

- `src/repository/closure/tips_tests.rs` (new, Task 1): one table over the publication seam (`RemoteWorld`), each row a close with tips: tips that match close; a ticket branch or local primary moved before the close (consent refusal); a peer's push to the ticket's branch or the primary after the consent (the context child refuses, or the integration check does); a replay of a refused request; no tips. Each refusal: `external_change`, the primary and the remote unchanged, no operation unfinished, and a poll right after answers `ok`.
- `src/factory/records_tests.rs` (Task 2): the `rails` migration of a Cycle 06b store; the new records.
- `src/factory/config_tests.rs`, `worker_tests.rs` (Task 3).
- `src/factory/notices_tests.rs` (new, Task 4): recipients and their order, told once per recipient and reason, the outbox across a stop, the budget and the checks.
- `src/factory/act_tests.rs` (new, Tasks 5 and 6): the `notify` action, no action without a publication, letting go whatever the take; the close action's table, test-first (A-6).
- `src/factory/rails_tests.rs` (new, Task 7): timeout, `max_runs`, `no_commits`, backoff, `stop --now`, restart with an ending, all with the injected clock.
- `src/factory/clear_tests.rs` (new, Task 8) and `tests/cli/factory.rs` (Task 8): the verb's answers and the dispatcher's clear, test-first.
- `src/factory/status_tests.rs`, `src/bin/manyhands-cli/dispatcher_tests.rs`, `tests/cli/factory.rs` (Task 9).
- `src/factory/dispatcher_tests.rs` (Task 10), `src/factory/setup_tests.rs` (Task 11).
- `review_approve_and_close` in `src/factory/end_to_end_tests.rs` (Task 12).
- `factory_publishes_and_closes_over_ssh` in `tests/remote_polling.rs` (Task 13). Why SSH: the close's own synchronization of the ticket's branch, its publication of the primary and its guarded removal of the published ticket branch, and the factory's synchronization before them, are transport behavior the seam replaces; this is the one end-to-end check that they connect over SSH. Its host is the test target's own, over the public `WorkerHost`, `prepare_worker` and `pack_worker`, since the test hosts are `cfg(test)` (F-20).

## Named Edits To Pre-Existing Tests

E-1. **The migration lists**: `the_store_is_private_and_migrates_once` (`src/factory/store_tests.rs:289`), `TABLES` (`records_tests.rs:34`), `the_migration_upgrades_cycle_04s_store` (`:137`, its count at `:185`) and `the_runs_migration_upgrades_cycle_06s_store` (`:1695`, its count at `:1794`) gain `rails` and its tables.
E-2. **`FactoryConfig` literals** (F-15) gain `rails: Rails::default()`.
E-3. **`WorkerRun` implementations** `NeverEnds` and `HookedRun` (`run_tests.rs:888`, `:927`) and `ScriptedRun` (`worker.rs:413`) gain `end`.
E-4. **Tests of the refusals this Cycle removes** are deleted: `factory_status_watch_is_not_available_yet` (`tests/cli/factory.rs:2221`) and `status_watch_and_id_answer_command_unavailable_before_reading` (`src/bin/manyhands-cli/dispatcher_tests.rs:527`); new tests pin `--watch` and `--id`.
E-5. **The `--once` and `--until-idle` texts** in `tests/cli/factory.rs:2365, 2389` and `dispatcher_tests.rs:899, 906` name Cycle 07.
E-6. **Reason strings** in `tests/cli/exits.rs:29`, `tests/mutation_contract.rs:1919` and `tests/cli/collaboration_exits.rs:1019, 1311` name Cycle 07.
E-7. **Goldens, schemas and inventories**: `help_root.json` (the five summaries, and `factory clear`), `factory_status.json` (the new members), `factory_status.schema.json`, `factory_stop.schema.json:17`, `tests/cli/inventory.rs:115, 382` and `tests/read_contract.rs`'s schema list (`factory clear`).
E-8. **Statuses built by hand**: `a_status_built_by_hand_is_published_member_by_member` (`dispatcher_tests.rs:218`) and `a_status_built_by_hand_is_rendered_as_escaped_lines` (`:285`) gain the new members, empty.
E-9. **Lists Task 0 finds** that pin this Cycle's enums (an exhaustive match in a test, a catalog list): each is named in the ledger before it is edited, and only this Cycle's names are added (U-6).

## Document Amendments

D-1. **The RFC** (`docs/RFC/implementation-queues.md`), an amendment dated the day Task 14 writes it and naming Cycle 06c, written after the code (Cycle 06b's Task 12 lesson): "The dispatcher" (actions after a run, the close, letting go, the rails, `stop --now`, clear requests, `--once` and `--until-idle`, restart), "The approval check" (the tips in place of the lock), "Safety rails, notices and operating commands" (who is told, the keys, `factory clear` and `factory status`), "Conflicts and parked tickets" (the operator's resolution recorded), and the pause list's `unreadable` (carried 7).
D-2. **The CLI contract** (`docs/RFC/cli-contract.md`): the `factory run`, `stop` and `status` rows (219-221), a `factory clear` row, the events amendment's new kinds and stop reasons, and the `command_unavailable` text at 1303-1307.

## Rulings

R-1. A new `pub(crate)` entry for the close with tips, not a field of `CloseTicketRequest`, whose 26 literals would all change. Cost if wrong: a second entry point to keep in step with `close_ticket`.
R-2. The tips ride in the runner's request, none for promotion and `ticket close`. Cost: a missed caller reads none and behaves as today.
R-3. Every tip refusal answers `external_change`, the code a moved close already has (F-6); no code is added. Cost: the operator reads the same code for "moved" and for a changed consent.
R-4. The factory's close previews and confirms in one request, the operator's standing consent (PRD decision 2), journaled as `ticket close`, so a resend under the same ID returns the stored answer or continues. Cost: the request records count one more kind of factory request.
R-5. The approval check's records are loaded after the action's own poll and publication. Cost: one store read per close.
R-6. T is the clone's ticket branch tip once it equals its published copy, and P the remote-tracking primary once the branch contains it; until both hold the run waits at `acting` within Cycle 06b's sending limits. Cost: a primary that moves at every tick keeps the close waiting, told once under `run:`.
R-7. The action follows the status in the ticket's file at the published tip, so a person's change merged into the publication counts. Cost: a run whose status a person changed in the meantime acts on the person's status.
R-8. The action's workflow is the tick's approved one (`RunEnv.workflows`), never read again (Cycle 06b's Task 9 lesson); no workflow for the repository waits under `workflow_missing`. Cost: a run waits while its repository's governance is paused.
R-9. The person is read from the published index and the approved workflow; an assignee or owner that is not a valid identity is passed over. Cost: a malformed assignee's ticket goes to the queue's owner.
R-10. Notices are told per recipient, the operator's under the role `operator` and a person's under `person:<identity>`; `told_all` keeps answering the operator's rows, so Cycle 06b's notices and tests are unchanged. Cost: a change of operator in `factory.toml` does not re-tell subjects already told.
R-11. One tick runs notice commands for at most 60 s of the dispatcher's clock. Cost: a backlog takes several ticks.
R-12. Telling stops for the tick at a stop request (kept as the pending stop), a lost lock or Ctrl-C. Cost: notices are late, never lost.
R-13. An outbox notice is deleted once every recipient is told. Cost: a recipient whose command keeps failing is tried at every tick, within the budget.
R-14. The timeout counts from `window_began` (F-14), checked at every tick and one-second step. Cost: a run's preparation counts toward its timeout.
R-15. A recorded ending wins over the host's end and over `interrupted` at a restart. Cost: none found; both count as no commit.
R-16. A rate-limited run's work is checked and published as any run's. Cost: none; the PRD only excludes it from the limits.
R-17. Stuck is decided when a run of kind `run` reaches letting go, counting the ticket's runs across agents. Cost: a ticket whose agents each make no commit is stuck sooner (Known Limit).
R-18. Backoff is read from the store (the worker's last run ended `rate_limited` and when), with no table of its own. Cost: a restart keeps the backoff, which is wanted.
R-19. A `stop_now` with nothing at `running` stops as `stop`. Cost: none.
R-20. `factory clear` reads the store directly, as `factory status` does, takes no lock and needs no key. Cost: a request may find the ticket changed by the time the dispatcher takes it, which answers `nothing_to_clear`.
R-21. Clear requests are taken whatever their time, unlike stop requests. Cost: an old request made while no dispatcher ran is done at the next start, which is the point.
R-22. A clear run's worker and agent are the ticket's holder's or its last run's, and it begins nothing on the host. Cost: a run row with no host run, as a `release` run has.
R-23. A park is ready to clear when the ticket's worktree is on the ticket's branch with no merge in progress and no status entry other than ignored files. Cost: an untracked scratch file blocks the clear until removed.
R-24. The clear records the published resolution's tip in `park_resolutions`, beside Cycle 06b's recording of the dispatcher-authored commits as the factory's. Cost: one more table.
R-25. `--watch` compares rendered texts and reads every second with the CLI's sleep. Cost: one store read a second.
R-26. `--id` adds a `ticket` member to the same data, null without it. Cost: a larger closed schema.
R-27. `--once` counts the first run of kind `run` this dispatcher began, through its action and letting go. Cost: a dispatcher that only pays owed writes never stops under `--once` until a run begins; `--until-idle` is the one for that.
R-28. Carried 1 counts failures in memory; a restart starts over. Cost: a failure that persists across restarts is told one tick later.
R-29. Carried 2 observes the host of every set-up repository each time `factory setup` runs. Cost: one connection per repository.
R-30. Carried 7 changes the RFC, not the code (Cycle 06's ruling 4-4). Cost: none.
R-31. No result code is added: `factory clear` answers `item_not_found` for a ticket the store does not hold and `already_applied` for one with nothing to clear. Cost: `already_applied` reads as "nothing to do".

## Unverified

U-1. What the runner does with a context child's error today, and whether a child's `merge_required` leaves the close's record answered and no operation unfinished, or resumable; K-1 requires the former. Task 1's design checkpoint.
U-2. Whether the factory's synchronization of a ticket's branch answers `merge_required` when only the published primary moved (the close's child with `refuse_divergence`); K-1's integration check catches it either way. Task 1 reads it.
U-3. The host verb that replaces a pin in the factory's data, for carried 2's message. Task 11 reads the host verbs.
U-4. Whether every `clone_changed` reason starts with a code and `": "`: `setup.rs:937` does; `dispatcher.rs:253` copies an override. Task 11 checks.
U-5. Whether any test asserts the steps of a published run in a way the `acting` step changes; F-9 says no test workflow has actions. Task 0 checks.
U-6. Which tests pin lists this Cycle extends (E-9). Task 0 lists them.

## Design Checkpoint Obligations

- **Task 1** (the close with tips): the implementer writes the table first, runs it red, and stops with U-1 and U-2 answered before changing the runner.
- **Task 6** (the close action): the table of K-13 first, red, then the steps.
- **Task 8** (`factory clear`): the table of K-10's parts first, red, including a park whose worktree is not ready and one whose resolution conflicts.

## Alternatives Rejected

- **Holding the repository's lease across the check and the close:** the lease is the library's own and the close takes it itself (Departures).
- **A field on `CloseTicketRequest`:** 26 literals (R-1).
- **Re-checking after a refused close within the tick:** decision 3 and the ticket hand the ticket back.
- **A table of backoffs:** the runs already hold it (R-18).
- **Per-recipient subjects in the subject text:** a recipient column keeps subjects stable (R-10).
- **A clear that acts directly:** decision 2.

## Risks

- **The close runner is shared with promotion.** Part A touches `promote_inner` and `prepare_integration_for`; the tips are optional and checked only when present, and the existing closure and promotion tests run in the fast tier.
- **The store migration rebuilds three tables.** A Cycle 06b store must keep every row; A-2's test copies one of each.
- **Notices to people go to addresses in tickets.** The notice command is the operator's, run with the cleaned values only (Cycle 06), and carries no path, ref, commit or system text.
