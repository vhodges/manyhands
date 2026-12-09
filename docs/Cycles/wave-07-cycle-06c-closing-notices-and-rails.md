---
id: 01M9EESP3AJB4BPG6EDZWS4T8D
title: 'Wave 07 Cycle 06c: The Dispatcher Closes, Notifies And Keeps To Its Rails'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06c: The Dispatcher Closes, Notifies And Keeps To Its Rails

Ticket: vh-0z35y (`01M9BTJTH2JDEB6X5H54W11P45`), branch `manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 06c design](../plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-design.md). Plan: [Cycle 06c implementation plan](../plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-implementation.md).

Status: **draft**, revision 1, 2026-12-09. Not yet reviewed or approved. Nothing has been run.

## Purpose And Authority

Cycle 06b runs workers through a worker host, checks their work with the guard, publishes it, flags refused runs and parks tickets whose work meets a conflict. This Cycle finishes the dispatcher: it runs the workflow's `close` and `notify` actions after a run, closes approved work through a close that refuses when the ticket or the primary moved after the approval check, hands tickets back to their people, applies the safety rails, ends runs on `factory stop --now`, clears flagged, parked and stuck tickets, and shows all of it in `factory status`.

Authorities, in order: the owner's decisions below; the [Implementation Queues RFC](../RFC/implementation-queues.md) (approved 2026-12-04, with the dated amendments of Cycles 03 to 06b), sections "The dispatcher" (step 5 of "After a run"), "The approval check", "Safety rails, notices and operating commands" and "Conflicts and parked tickets", and its decisions 11, 12 and 14; the [Implementation Queues PRD](../PRD/implementation-queues.md) (0.4), `MH-DISPATCH-004`, `MH-DISPATCH-005`, `MH-OPS-001` to `MH-OPS-003` and `MH-TRUST-002`; Cycle 05's obligation 7 ([Cycle 05](wave-07-cycle-05-guard-and-approval-check.md)); Cycle 06b's obligations on this Cycle ([Cycle 06b](wave-07-cycle-06b-running-and-publishing.md), "Explicit Exclusions And Downstream Obligations"); the Minor findings carried from Cycle 06 (comment `01M9BHBMXKRKER51560JSSVCYG` on vh-ydygm); [AGENTS.md](../../AGENTS.md).

## Entry Evidence And Dependency Boundary

| Prerequisite | Evidence |
| --- | --- |
| Cycle 06b (vh-ydygm) closed | Merged to main 2026-12-09 at `889cc515`; its documents promoted (main `88d0d891`) |
| Cycle 05's approval check | `approval_check` (`src/factory/approval.rs:165`), with no caller outside tests |
| Cycle 06's store, notices and status | `src/factory/store.rs`, `records.rs`, `notice.rs`, `status.rs` |
| Cycle 06b's runs, owed writes, letting go and the test seam | `src/factory/run.rs`, `run/after.rs`, `run/passed.rs`; `src/repository/transport/local_remote.rs` |
| The library's ticket close | `close_ticket` (`src/repository/closure/mod.rs:686`) through the lifecycle runner (`src/repository/promotion/run.rs:566`) |
| Planning base | origin/main `88d0d891`, merged into the ticket branch at `fb503ec0` |

Cycle 07 (vh-pwd36) and Cycle 07b run alongside this Cycle and give the dispatcher its sandboxed worker host and the harness profiles; nothing here waits for them. The interfaces both sides use were agreed with the Cycle 07 planning session on 2026-12-09 (K-8, K-12).

## Scope

1. A ticket close that takes the tips it was checked against and refuses, writing nothing, when the ticket's branch or the published primary has moved from them (Cycle 05's obligation 7), as a library change that leaves `ticket close` as it is.
2. The workflow's actions after a run: `notify` and `close`, with the approval check, the hand-back of a ticket whose approval is void or whose close was refused, and a close that stops for recovery reported and not retried.
3. Notices about tickets to their people: the assignee, else the queue's owner, else the operator, with flags, parks and stuck tickets also told to the operator.
4. The rails: the run timeout, the maximum runs, stuck tickets and the backoff after a rate limit, with an injected clock, and their `factory.toml` keys; the host's way to end a run and its rate-limited end.
5. `factory stop --now`, which ends runs in progress and keeps and checks their work.
6. `factory clear --id <ticket>` for flagged, parked and stuck tickets and runs that wait for a person, including publishing the operator's resolution of a park.
7. `factory status`: runs, flags, parks, stuck tickets, backoffs and clears; `--id <ticket>` and `--watch`.
8. `factory run --once` and `--until-idle` in the library's loop; their CLI flags stay unavailable until Cycle 07.
9. Every text that says a flag arrives with Cycle 06b (Cycle 06b's obligation 7).
10. The Minor findings 1 to 5 and 7 carried from Cycle 06.
11. The RFC and CLI contract amendments these need.

## Explicit Exclusions And Downstream Obligations

**Excluded:** the sandbox, the network, the worker host that `factory run` uses and the signals that end a harness (Cycle 07); the harness profiles, the detection of a rate limit and the harness home (Cycle 07b); `factory check`, `factory login` and `factory follow` (Cycles 07 and 07b); this project's definitions and the retirement of `scripts/ticket-loop` (Cycle 08); Cycle 06's carried item 6, which stays as Cycle 06's decision 16 left it; the guard's limit with new tickets (vh-a094c).

**This Cycle's obligations on Cycle 07** (vh-pwd36):

1. **Ending a run.** Cycle 07's host implements `WorkerRun::end(&mut self, grace: Duration)` (K-8): it sends the run's harness `SIGTERM`, then `SIGKILL` once `grace` has passed, without blocking the dispatcher, and then packs out as after any run, so that `finished()` reports the end as usual. Ending a run that has ended does nothing.
2. **`factory run`'s host and its flags.** Cycle 07 gives `factory run` its host through `Dispatcher::with_host`, and makes `--once` and `--until-idle` available, rewriting their messages and pinned tests (K-12), if this Cycle has landed by then; otherwise whichever of the two lands second does it.

**This Cycle's obligation on Cycle 07b:** its host reports `RunEnd::RateLimited` when a harness's rate-limit patterns match, after packing out (K-8).

**Cycle 06b's obligations on this Cycle** are met as follows: 1 (counting runs) by K-8; 2 (parks) by K-10; 3 (flags) by K-10 and K-11; 4 (telling again) by K-7 and K-10; 5 (letting go called again) by K-6 and K-8; 6 (the factory's synchronization for the close's preliminary publication) by K-5; 7 (help and messages) by K-12; 8 (a run that waits for a person) by K-10.

**Cycle 05's obligation 7** is met by K-1, K-2 and K-5, with the departure below.

## Departures From The RFC And The Ticket

- **Expected tips instead of the repository's lock.** The RFC's approval check has the dispatcher hold "the repository's lock from the check through the close". The library's lease is not reachable from the factory (it is the repository's own, `src/repository/coordination.rs:140`, `pub(super)`), and a close that took it while the dispatcher held it would answer `busy`. The close is instead given the commit T and the published primary P the check ran against, and refuses before its checkpoint when either moved, which is Cycle 05's obligation 7's "abandon or re-check before it merges" (K-1).
- **The close's own synchronization never merges when given tips** (K-1), as the factory's synchronization (Cycle 06b's K-2) never does.
- **`factory clear` is a request** (decision 2) that the dispatcher carries out at its next tick, or its next start; the command answers when the request is recorded, and the result shows in the events, the notices and `factory status`.
- **A hand-back writes no status** (decision 3): the dispatcher tells the ticket's person why and lets go of the ticket, and the ticket keeps the close status until a person acts.
- **The signals belong to the host.** This Cycle decides when a run is ended and calls the host's `end` with the RFC's 60 s; Cycle 07's host sends `SIGTERM` and `SIGKILL`. A rate limit is detected by Cycle 07b's host and reported as an end of its own.
- **`--once` and `--until-idle`** work in the library and stay `command_unavailable` in the CLI until Cycle 07 gives `factory run` a host (the ticket's scope).
- **Backoff is per worker,** as `MH-OPS-002` has it ("The worker backs off"), not per harness login.

## Required Contract

K-1. **The close with expected tips.** A library close, for the dispatcher only, that takes `ClosureTips { context, published_primary }` besides what `close_ticket` takes and closes as `close_ticket` does, except: (a) before its record begins, under its consent lease, it refuses, writing nothing, when the preview's ticket branch tip is not `context` or the published primary (the remote-tracking primary with a publication remote, the local primary without one) is not `published_primary`; (b) its own synchronization of the ticket's branch refuses divergence instead of merging; (c) after that synchronization and before its checkpoint, under its integration lease, it refuses, writing nothing more, when the ticket's branch is not `context` or the published primary is not `published_primary`. Each refusal answers `external_change`, leaves the close's record answered and no operation unfinished, so the next poll, synchronization or close of the repository is not held. `close_ticket`, `ticket close` and the close's preview are unchanged.

K-2. **The factory's close.** A library call, for the dispatcher only, that takes a request ID, the clone's root, a ticket and the tips, and runs through the ordinary request boundary as `ticket close` does (journaled with the command `ticket close`, so the same request ID returns the stored answer or continues the close): it previews the close, refuses with `external_change`, writing nothing, when the preview's ticket branch tip is not the tips' `context`, and otherwise confirms the preview's expectation through K-1. It answers with the envelope `ticket close` answers with.

K-3. **The store.** A fourth migration, `rails`, keeps: each run's action and its result, and whether the dispatcher is ending it and why (`timed_out` or `stopped`); the steps `acting` and `clearing`, the run kind `clear`, the owed write kind `close`, and the outcome `cleared`; the ends `timed_out`, `stopped` and `rate_limited`; a ticket's stuck mark (the run and the reason, `max_runs` or `no_commits`) and the run after which its runs are counted; the notices told, by subject and recipient; the notices owed about tickets until each is told; and the clear requests with their results. A store of Cycle 06b's migrates once, keeping every row; Cycle 06b's notices stay told to the operator.

K-4. **Actions after a run.** A run whose outcome is `published` reads the ticket's status in its file at the published branch tip and the action the repository's workflow, as approved for the tick, attaches to it. With no action it goes on to letting go as in Cycle 06b. With one it goes to step `acting`, with the action recorded in the same step, and does it: `notify` tells the ticket's person (K-7) with the reason `notify` and lets go of the ticket (K-6); `close` is K-5. The action is decided once for a run and never again, so a restart repeats no action. No run whose outcome is not `published` acts.

K-5. **The close action.** At `acting` with `close`: the repository is polled and recorded; the published ticket branch and the published primary are brought into the ticket's branch and the branch published with Cycle 06b's factory synchronization, as often as its rules allow in a tick, until the branch equals its published copy and contains the published primary; then T is the ticket's branch tip and P the published primary's, the approval check runs against them with the store's records and the tick's approved workflow, and: a void approval hands the ticket back (K-6) with the void's reason; an approval that holds owes the close under a new request ID with T and P, then sends it (K-2), and K-13 says what each answer does. The dispatcher never closes a ticket whose approval was not checked against the tips the close was given.

K-6. **Handing back and letting go.** A ticket is handed back when its approval is void or its close was refused (`external_change`): its person is told with the reason (decision 3), the run's action result records it, and the run goes to letting go. Letting go (Cycle 06b's K-11) lets go of the ticket whatever the agent's `take` says when the run notified, handed back or made the ticket stuck (K-8): the worker record is removed and published and the hold released, as for a flagged ticket. The ticket's status is never written by the dispatcher.

K-7. **Notices about tickets.** A ticket's person is its assignee, as the published index reads the ticket, else the owner of its queue in the repository's workflow as approved for the tick, else the operator. The table below says who is told of what; each recipient of a subject is told once per reason, and a recipient whose identity is the operator's is told once, as the operator. The notice command runs once per recipient with `MANYHANDS_NOTICE_RECIPIENT` naming them (Cycle 06's notices). Notices caused by a step (`notify:`, `handback:`, `close:`, `clear:`) are written in the step's store transaction and told from the store until every recipient is told, so a stop loses none; flags, parks and stuck tickets are told from the ticket's state at every tick, as Cycle 06b's flags and parks are. One tick runs notice commands for at most 60 s in all, and checks the stop requests, the lock and Ctrl-C before each; what it does not tell waits for the next tick. No notice carries a path, ref name, commit ID or system text.

| Subject | Told to | Reasons |
| --- | --- | --- |
| `flag:<repository>:<ticket>:<run>` | the person and the operator | the flag's reason (Cycle 06b) |
| `park:<repository>:<ticket>:<run>` | the person and the operator | the park's reason (Cycle 06b) |
| `stuck:<repository>:<ticket>:<run>` | the person and the operator | `max_runs`, `no_commits` |
| `notify:<repository>:<ticket>:<run>` | the person | `notify` |
| `handback:<repository>:<ticket>:<run>` | the person | the approval check's void reasons; `close_refused` |
| `close:<repository>:<ticket>:<run>` | the operator | the close's answer code (K-13) |
| `clear:<repository>:<ticket>:<request>` | the operator | `park_unresolved`, `conflict`, or a write's answer code |
| `record:<repository>` | the operator | `record_failed` (K-14) |
| `run:`, `skip:`, `pause:`, `poll:`, `dispatcher` | the operator | as in Cycles 06 and 06b |

K-8. **The rails.** `factory.toml` takes `run_timeout_minutes` (1 to 1440, default 180), `max_runs` (1 to 1000, default 15) and `rate_limit_backoff_minutes` (1 to 1440, default 30); a value of the wrong type is `wrong_type` and one outside its range `out_of_range`. A worker host's run gains `end(&mut self, grace)`, which asks the host to end the run's harness now and never blocks; a run's end gains `RateLimited`, the host's report that the harness's rate limit ended the run. **Timeout:** a run at `running` whose window began at least the timeout before the dispatcher's clock, checked at every tick and every one-second step, is ended once with a grace of 60 s, its ending recorded as `timed_out`; its end is `timed_out` whatever the host reports, and its work is checked and published as any run's. **Counting:** a ticket's counted runs are its runs of kind `run` after the run its last clear named (or all), whose end is neither `not_started` nor `rate_limited`; a counted run made no commit when its outcome is `no_change` or its end is `failed`, `interrupted`, `timed_out` or `stopped`. **Stuck:** when a run of kind `run` reaches letting go and the ticket has `max_runs` counted runs (`max_runs`), or its last two counted runs made no commit (`no_commits`), the ticket is marked stuck with the run and the reason, let go (K-6) and told (K-7); no worker takes a stuck ticket (Cycle 06). **Backoff:** a run that ended `rate_limited` counts for neither, and its worker begins no run until `rate_limit_backoff_minutes` after that run ended; it keeps the ticket it holds.

K-9. **`factory stop --now`.** A `stop_now` request, taken at a tick or a one-second step, ends every run at `running` once with a grace of 60 s, its ending recorded as `stopped`, and the dispatcher then stops as for `stop` (Cycle 06b's R-25: no run begins, and it stops when none is at `running`). A `stop_now` taken while a stop is draining does the same. A run so ended ends `stopped`, its work is checked and published, and it counts as one that made no commit.

K-10. **`factory clear --id <ticket>`.** The command refuses `--repo`, takes no lock and reads no key; with no factory directory it answers `invalid_path`. It finds the ticket in the store across the repositories `factory.toml` lists: none answers `item_not_found`; a ticket with nothing to clear (no flag, park or stuck mark, and no unended run of kind `run` at a step other than `started` or `running`) answers `already_applied`; otherwise it records a clear request and answers `ok` with the ticket, its repository, what will be cleared and the request's ID (decision 2). The dispatcher takes every untaken clear request at each tick after paying owed writes and polling, whenever it was made, and starts a run of kind `clear` for its ticket at step `clearing` unless the ticket has an unended run. At `clearing`, in order: an unended run of kind `run` at a step other than `started` or `running` ends `failed:cleared`, outcome `no_change`, its refs deleted and its hold released (Cycle 06b's obligation 8); a flag's run refs are deleted and the flag removed; a park needs the ticket's worktree in the factory clone on the ticket's branch with no merge in progress, no conflict and no uncommitted change, else the park stays and the operator is told `park_unresolved`; then the published branches are brought in (a conflict keeps the park, `conflict`), the branch's commits beyond its published copy are recorded as the operator's resolution, the branch is published with the factory's synchronization, the worker record is removed and published, the run's refs are deleted and the park removed (Cycle 06b's obligation 2); a stuck mark is removed and the ticket's runs are counted after its latest run. The ticket's `flag:`, `park:`, `stuck:` and `run:` subjects are then forgotten for every recipient (Cycle 06b's obligation 4). The clear run ends with outcome `cleared`, the request records its result (`cleared`, `park_unresolved`, `conflict`, `nothing_to_clear`, or a write's answer code), and the event `cleared` says so.

K-11. **`factory status`.** The status adds: each unended run (run, repository, ticket, worker, agent, kind, step, when it began and the seconds since); each ticket the store marks flagged, parked or stuck, with the mark's run and reason, its counted runs and its last result; each worker in backoff and until when; each pending clear request; and, for a repository skipped as `clone_changed`, the code of the change (K-14). `--id <ticket>` adds the ticket's detail: its repository, holder, flag (run, rule, reason and subject), park (run, reason and path), stuck mark, counts and its runs, newest first, at most 50; a ticket the store does not hold answers `item_not_found`. `--watch` reads the status again every second and prints it each time it changed, until Ctrl-C, which ends it with `ok`; with `--json` each print is one envelope on one line. The status, `--id` and `--watch` take no lock and write nothing.

K-12. **`--once`, `--until-idle` and the texts.** The library's loop can stop after one run: once the first run of kind `run` this dispatcher began has ended, beginning no other (stop reason `once`); or when idle: at the end of a tick with no unended run, no pending clear and no worker that chose a ticket (stop reason `idle`). Both stop as a stop request does. The CLI's `factory run --once` and `--until-idle` still answer `command_unavailable`, now saying they arrive with Cycle 07, which gives the factory its worker host. `factory status --watch` and `--id` and `factory stop --now` work, and every message, help text, schema description, contract row and test text that said one of them arrives with Cycle 06b is rewritten.

K-13. **Answers and restart.** The close's answers (K-2) have one effect each; the table is closed. Owed closes and clears are sent again under their recorded IDs before any poll, as Cycle 06b's owed writes are. A restart finds a run at `acting` with its action recorded and goes on from there: an unpaid close is sent again, and a close not yet owed is prepared again from the poll. A run of kind `clear` at `clearing` goes on from the first of its parts not yet done. A run the dispatcher was ending when it stopped ends with the recorded ending, not `interrupted`.

| Answer of the factory's close | Effect |
| --- | --- |
| `ok`, `discovery_pending`, `already_applied` | paid; the action's result is `closed` and the event `closed` printed; letting go releases the hold of the closed ticket |
| `ticket_closed` | paid; the action's result is `closed_elsewhere`; letting go releases the hold |
| `external_change`, `merge_required`, `reconfirmation_required` | paid; the ticket is handed back with the reason `close_refused` (K-6) |
| `busy`, `poll_yielding` | owed; sent again under the same request ID at the next tick |
| `unlock_required`, `unlock_failed`, `no_selected_key`, `key_unavailable`, `key_rejected` | the dispatcher stops, as for Cycle 06's polls; the close stays owed |
| Any other answer, `recovery_required`, `push_rejected`, `transport_unavailable` and `cancelled` among them | paid; never sent again (`MH-DISPATCH-004`); the action's result is `close_stopped` with the code; the operator is told once under `close:` (K-7); the run goes to letting go |

K-14. **The carried findings.** (1) A repository whose recording fails on Git at two ticks in a row, at the tick's recording or a run's, tells the operator once under `record:<repository>` with `record_failed`, forgotten when a recording succeeds. (2) `factory setup` checks the host pin of a repository already set up as it does a new one's: an unpinned host asks for consent, a host that presents another key answers `host_replacement_required` with a message naming the command that replaces the pin in the factory's data. (3) `factory status` gives a `clone_changed` repository the code of the change. (4) Notices are bounded and checked between (K-7). (5) `factory setup` checks for Ctrl-C before it sends a recorded poll again, and keeps the poll's row when it stops there. (7) The RFC's pause list says what the code does: `unreadable` applies when the governing repository's clone is missing, not registered or changed.

K-15. **Events.** `factory run` prints the new events `closed`, `handed_back`, `close_stopped`, `stuck`, `ending_run`, `backing_off` and `cleared`, each as one line and, with `--json`, one JSON object per line (the design gives their members), and the stop reasons `once` and `idle`. Events, like notices, carry no path, ref name, commit ID or system text.

## Acceptance And Exit Evidence

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A-1 | K-1, K-2: the close with tips closes, and refuses with nothing written or left unfinished when the ticket's branch or the primary moved, locally or on the remote | Library table over the publication seam (Task 1) | planned |
| A-2 | K-3: a Cycle 06b store migrates once and keeps its rows | Migration test (Task 2) | planned |
| A-3 | K-8: the three keys parse with their defaults and refuse wrong types and ranges; `end` and `RateLimited` reach the test hosts | Config table and host tests (Task 3) | planned |
| A-4 | K-7: who is told, once per recipient and reason; the outbox survives a stop; the 60 s budget and the checks between notices | Dispatcher table with the injected clock (Task 4) | planned |
| A-5 | K-4, K-6: the `notify` action; no action without a publication; letting go whatever the take | Run table (Task 5) | planned |
| A-6 | K-5, K-13: the close action through each answer, void approvals and restart | Run table, test-first (Task 6) | planned |
| A-7 | K-8, K-9: timeout, maximum runs, two runs with no commit, backoff, `stop --now`, with the injected clock | Rails table (Task 7) | planned |
| A-8 | K-10: `factory clear` for each mark and a waiting run, and a park's resolution published | CLI tests and run table, test-first (Task 8) | planned |
| A-9 | K-11: status members, `--id`, `--watch` | Library and CLI tests, golden and schema (Task 9) | planned |
| A-10 | K-12: `--once`, `--until-idle`, and no text promising Cycle 06b | Loop tests, CLI tests, a grep that finds none (Task 10) | planned |
| A-11 | K-14: the carried findings | Dispatcher and setup tests (Task 11) | planned |
| A-12 | The ticket's acceptance: the library end-to-end test with a fake harness through review, approval and close, with a void approval and a close refused because the ticket moved | `review_approve_and_close` (Task 12) | planned |
| A-13 | The ticket's acceptance: one SSH case in which the dispatcher publishes and closes | `factory_publishes_and_closes_over_ssh` in `remote_polling` (Task 13) | planned |
| A-14 | The RFC and CLI contract say what the code does | Amendments checked against tests and lines (Task 14) | planned |
| A-15 | AGENTS.md's gates | Static gates, fast tier, the SSH targets the table selects, `git merge-tree` (Task 15) | planned |

## Product-Owner Decisions

Decisions 1 to 3 of 2026-12-09, answering the planning questions:

1. **One Cycle** (2026-12-09). The close and notify actions, notices to people, the rails, `stop --now`, `factory clear`, `factory status --watch` and `--id`, `--once` and `--until-idle`, the carried findings and the SSH case stay in this Cycle, about fifteen tasks. Chosen over a split into 06c and 06d.
2. **`factory clear` is a request to the dispatcher** (2026-12-09). The command checks the ticket and records a request in the store, as `factory stop` does; the dispatcher, the clone's only writer, carries it out at its next tick or start, publishing a park's resolution with the key it holds. Chosen over a clear that works directly with the factory stopped, and over both.
3. **A hand-back leaves the status** (2026-12-09). On a void approval or a refused close the dispatcher tells the ticket's person the reason and lets go of the ticket, removing and publishing the worker record, and writes no status; a person approves again or closes by hand. Chosen over a hand-back status named in the workflow.

## Known Limits

- **No worker in production.** `factory run` still gives the dispatcher no host, so none of the actions or rails runs in production until Cycle 07.
- **A primary pushed after the close's last check** (K-1's (c)) and before the close's own push makes that push refuse; the close stops for recovery, is reported to the operator and is not retried, and the repository is skipped until the operator recovers it.
- **A person's push to the ticket's branch after the close's synchronization** and before its cleanup makes the guarded removal of the published branch refuse; the close stops at its cleanup and is reported, and the person's commit stays on the published branch of a closed ticket.
- **Backoff is per worker:** the workers of one harness login each meet a rate limit before backing off.
- **A handed-back ticket keeps the close status** until a person approves again or closes it by hand (decision 3).
- **A clear takes effect only while a dispatcher runs;** until then `factory status` lists it as pending.
- **Stuck counts a ticket's runs across its agents,** so an implementer's and a reviewer's runs with no commit in a row make it stuck.
- **`--watch` reads the store every second** for as long as it runs.
- **Cycle 06b's Known Limits stand,** except those this Cycle removes: flags and parks are cleared and shown, and the CLI no longer promises Cycle 06b.

## Open Questions

None. The owner answered three on 2026-12-09 (decisions 1 to 3).

**Notes for other records at approval** (the planning skill's step 9): Cycle 07's ticket (vh-pwd36) and Cycle 07b's ticket (vh-d0s9y) get a note with this Cycle's obligations on them; the Wave 07 document's Cycle 06c section names this Cycle's documents.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | The library's close binds no commit IDs with a remote, and its own synchronization may merge (Cycle 06b's F-14) | settled | K-1: the close takes tips and refuses divergence | `src/repository/promotion/observe.rs:1411-1421`; `src/repository/remote/sync.rs:6376-6390` |
| Planning | The repository's lease cannot be held from the factory | settled | Departure: tips instead of the lock | `src/repository/coordination.rs:140` |
| Planning | Split, clear's protocol, the hand-back's status | decision | Decisions 1 to 3 | AskUserQuestion, 2026-12-09 |
| Planning | Interfaces shared with Cycles 07 and 07b | settled | Agreed with the Cycle 07 session: `end`, `RateLimited`, the three keys, the flags | Cross-session messages, 2026-12-09 |
| Planning | All six carried Minors still hold | settled | K-14 | `src/factory/dispatcher.rs:1622-1631`, `setup.rs:736-740`, `pause.rs:206-216` |
