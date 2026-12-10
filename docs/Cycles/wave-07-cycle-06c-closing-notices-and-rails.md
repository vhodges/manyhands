---
id: 01M9EESP3AJB4BPG6EDZWS4T8D
title: 'Wave 07 Cycle 06c: The Dispatcher Closes, Notifies And Keeps To Its Rails'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06c: The Dispatcher Closes, Notifies And Keeps To Its Rails

Ticket: vh-0z35y (`01M9BTJTH2JDEB6X5H54W11P45`), branch `manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 06c design](../plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-design.md). Plan: [Cycle 06c implementation plan](../plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-implementation.md).

Status: **approved**, 2026-12-09 (decision 8): revision 4 (Cycle document `9113fb70`, design `780365b2`, plan `fcfc7f75`). Revisions 1 to 3 had independent reviews; revision 4 has not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 1, 2, 7 and 10 and the final review. Implementation: authorized, 2026-12-09 (decision 9). Nothing has been run.

Revision history:

- Revision 1 (Cycle document `fc13d490`, design `e8faa472`, plan `0eb96594`): first draft, after the owner's decisions 1 to 3. Three independent reviews (source and feasibility, contract and consistency, adversarial): 7 Blocking, 34 Important and 34 Minor findings in all.
- Revision 2 (Cycle document `4ef9493d`, design `ee6b59d3`, plan `e0b50105`): the reviews' findings, and the owner's decisions 4 to 7. A scoped re-review and an adversarial re-review: 4 Blocking, 12 Important and 20 Minor findings in all.
- Revision 3: the re-reviews' findings. The close's stops (K-1, K-13) and the clear (K-10), each with blockers in two rounds, are stated as tables of required outcomes, and their tasks are test-first with design checkpoints (the planning skill's rule for a third round). A third review (scoped, with an adversarial lens): 1 Blocking, 6 Important and 9 Minor findings.
- Revision 4: the third review's findings, in the rows of the tables. Revision 4 has not been independently reviewed.

## Purpose And Authority

Cycle 06b runs workers through a worker host, checks their work with the guard, publishes it, flags refused runs and parks tickets whose work meets a conflict. This Cycle finishes the dispatcher: it runs the workflow's `close` and `notify` actions after a run, closes approved work through a close that refuses when the ticket or the primary moved after the approval check, hands tickets back to their people, applies the safety rails, ends runs on `factory stop --now`, clears flagged, parked and stuck tickets, and shows all of it in `factory status`.

Authorities, in order: the owner's decisions below; the [Implementation Queues RFC](../RFC/implementation-queues.md) (approved 2026-12-04, with the dated amendments of Cycles 03 to 06b), sections "The dispatcher" (step 5 of "After a run"), "The approval check", "Safety rails, notices and operating commands" and "Conflicts and parked tickets", and its decisions 11, 12 and 14; the [Implementation Queues PRD](../PRD/implementation-queues.md) (0.4), `MH-DISPATCH-004` to `MH-DISPATCH-006`, `MH-WORKFLOW-002`, `MH-FIELD-004`, `MH-OPS-001` to `MH-OPS-003` and `MH-TRUST-002`; Cycle 05's obligation 7 ([Cycle 05](wave-07-cycle-05-guard-and-approval-check.md)); Cycle 06's obligations 3 and 6 for the close ([Cycle 06](wave-07-cycle-06-dispatcher-foundations.md)); Cycle 06b's obligations on this Cycle ([Cycle 06b](wave-07-cycle-06b-running-and-publishing.md), "Explicit Exclusions And Downstream Obligations"); the Minor findings carried from Cycle 06 (comment `01M9BHBMXKRKER51560JSSVCYG` on vh-ydygm); [AGENTS.md](../../AGENTS.md).

## Entry Evidence And Dependency Boundary

| Prerequisite | Evidence |
| --- | --- |
| Cycle 06b (vh-ydygm) closed | Merged to main 2026-12-09 at `889cc515`; its documents promoted (main `88d0d891`) |
| Cycle 05's approval check | `approval_check` (`src/factory/approval.rs:165`), with no caller outside tests |
| Cycle 06's store, notices and status | `src/factory/store.rs`, `records.rs`, `notice.rs`, `status.rs` |
| Cycle 06b's runs, owed writes, letting go and the test seam | `src/factory/run.rs`, `run/after.rs`, `run/passed.rs`; `src/repository/transport/local_remote.rs` |
| The library's ticket close | `close_ticket` (`src/repository/closure/mod.rs:686`) through the lifecycle runner (`src/repository/promotion/run.rs:566`) |
| Planning base | origin/main `88d0d891`, merged into the ticket branch at `fb503ec0`; main has since moved only by a screenshot (`c21a5394`) |

Cycle 07 (vh-pwd36) runs alongside this Cycle and gives the dispatcher its sandboxed worker host; Cycle 07b (vh-d0s9y) depends on this Cycle and on Cycle 07, and gives the harness profiles. The interfaces they share with this Cycle were agreed with the Cycle 07 planning session on 2026-12-09 (K-8, K-12, the obligations below).

## Scope

1. A ticket close that takes the tips it was checked against, never merges anything it did not check, and refuses, writing only its answered record, when the ticket's branch or the published primary has moved from them (Cycle 05's obligation 7), as a library change that leaves `ticket close` as it is.
2. The workflow's actions after a run: `notify` and `close`, with the approval check, the removal of the worker record before the close (decision 6), the hand-back of a ticket whose approval is void or whose close was refused, and a close judged by what it did (decision 4).
3. Notices about tickets to their people: the assignee, else the queue's owner, else the operator, with flags, parks and stuck tickets also told to the operator.
4. The rails: the run timeout, the maximum runs, stuck tickets, the backoff after a rate limit and after a host that fails to start (decision 5), with an injected clock, and their `factory.toml` keys; the host's way to end a run and its rate-limited end.
5. `factory stop --now`, which ends runs in progress and keeps and checks their work.
6. `factory clear --id <ticket>` for flagged, parked and stuck tickets and runs that wait for a person, including publishing the operator's resolution of a park (decision 7).
7. `factory status`: runs, run counts and last results, flags, parks, stuck tickets, backoffs, clears and who was told; `--id <ticket>` and `--watch`.
8. `factory run --once` and `--until-idle` in the library's loop; their CLI flags stay unavailable until Cycle 07.
9. Every text that says a flag arrives with Cycle 06b (Cycle 06b's obligation 7).
10. The Minor findings 1 to 5 and 7 carried from Cycle 06.
11. The RFC, Git workflow RFC and CLI contract amendments these need.

## Explicit Exclusions And Downstream Obligations

**Excluded:** the sandbox, the network, the worker host that `factory run` uses and the signals that end a harness (Cycle 07); the harness profiles, the detection of a rate limit and the harness home (Cycle 07b); `factory check`, `factory login` and `factory follow` (Cycles 07 and 07b); this project's definitions and the retirement of `scripts/ticket-loop` (Cycle 08); Cycle 06's carried item 6, which stays as Cycle 06's decision 16 left it; the guard's limit with new tickets (vh-a094c).

**This Cycle's obligations on Cycle 07** (vh-pwd36):

1. **Ending a run.** Cycle 07's host ends a run's harness when asked, as `WorkerRun::end(&mut self, grace: Duration)` says (K-8): `SIGTERM`, then `SIGKILL` once `grace` has passed, without blocking the dispatcher, and then it packs out as after any run, so that `finished()` reports the end as usual; ending a run that has ended does nothing. If this Cycle lands first, Cycle 07's host implements the trait method. If Cycle 07 lands first, its host's run gives the same behavior as an inherent method, and this Cycle's merge implements the trait method by calling it (agreed with the Cycle 07 session, 2026-12-09).
2. **`factory run`'s host and its flags.** Cycle 07 gives `factory run` its host through `Dispatcher::with_host`, and makes `--once` and `--until-idle` available, rewriting their messages and pinned tests (K-12), if this Cycle has landed by then; otherwise whichever of the two lands second does it.
3. **Host failures.** Cycle 07's host reports a failure to prepare or start a run as the existing `HostFailure` codes, which decision 5's backoff reads.

**This Cycle's obligation on Cycle 07b** (vh-d0s9y): its host reports `RunEnd::RateLimited` when a harness's rate-limit patterns match, after packing out (K-8).

**Cycle 06b's obligations on this Cycle** are met as follows: 1 (counting runs) by K-8; 2 (parks) by K-10; 3 (flags) by K-10 and K-11; 4 (telling again) by K-7 and K-10; 5 (letting go called again) by K-6 and K-8; 6 (the factory's synchronization for the close's preliminary publication) by K-5; 7 (help and messages) by K-12; 8 (a run that waits for a person) by K-10.

**Cycle 05's obligation 7** is met by K-1, K-2 and K-5, with the departure below. **Cycle 06's obligations 3** (record after a close's synchronization, before either check) **and 6** (check the lock before every close) are met by K-5.

**Cycle 06b's Known Limits that named this Cycle:** flags and parks are cleared and shown (K-10, K-11); the CLI no longer promises Cycle 06b (K-12); a host that keeps failing to start backs off (decision 5, K-8). A stop request is now also seen at every one-second step and before each notice, but a tick that checks and publishes a large run still delays it, which stays a Known Limit. The aggregate disk taken by refused runs' packs is bounded by nothing here beyond `factory clear` deleting a cleared run's refs; it stays a Known Limit, with Cycle 07's bounds on each pack.

## Departures From The RFC And The Ticket

- **Expected tips instead of the repository's lock.** The RFC's approval check has the dispatcher hold "the repository's lock from the check through the close". The library's lease is the repository's own (`src/repository/coordination.rs:140`, `pub(super)`), and a close that took it while the dispatcher held it would answer `busy`. The close is instead given the commit T and the published primary P the check ran against, refuses before its checkpoint when either moved, and never merges what moved after it (K-1), which is Cycle 05's obligation 7's "abandon or re-check before it merges".
- **The close never merges when given tips** (K-1): neither its synchronization of the ticket's branch nor its publication of the primary merges divergence, as the factory's synchronization (Cycle 06b's K-2) never does. The Git workflow RFC is amended (D-3).
- **The worker record is removed before a factory close** (decision 6), so a ticket the factory closes carries no worker record on the primary. Cycle 06b's Known Limit that a closed ticket keeps its record stays for a ticket a person closes while it is held.
- **`factory clear` is a request** (decision 2) that the dispatcher carries out at its next tick, or its next start; the command answers when the request is recorded, and the result shows in the events, the notices and `factory status`.
- **A hand-back writes no status** (decision 3): the dispatcher tells the ticket's person why and lets go of the ticket, and the ticket keeps the close status until a person acts.
- **The signals belong to the host.** This Cycle decides when a run is ended and calls the host's `end` with the RFC's 60 s; Cycle 07's host sends `SIGTERM` and `SIGKILL`. A rate limit is detected by Cycle 07b's host and reported as an end of its own.
- **`--once` and `--until-idle`** work in the library and stay `command_unavailable` in the CLI until Cycle 07 gives `factory run` a host (the ticket's scope).
- **Backoff is per worker,** as `MH-OPS-002` has it ("The worker backs off"), not per harness login; a worker whose host fails to start backs off too (decision 5).

## Required Contract

K-1. **The close with expected tips.** A library close, for the dispatcher only, that takes `ClosureTips { context, published_primary }` besides what `close_ticket` takes and closes as `close_ticket` does, except that it never merges into the ticket's branch or the primary anything that moved after T and P, and ends each of its stops as the table says. "Before the checkpoint" is before the close writes its closure commit; the published primary is the remote-tracking primary with a publication remote and the local primary without one. The table is closed and states outcomes; how the runner reaches each is Task 1's design checkpoint. `close_ticket`, `ticket close` and the close's preview are unchanged.

| What the close meets | Required outcome |
| --- | --- |
| Nothing moved | Closed: the primary holds the closure, published; the closure's commits and `closed_by` are the dispatcher's identity; the published ticket branch removed. |
| Before it begins (no record yet), the preview's ticket branch tip is not `context` or the published primary is not `published_primary` | `external_change`; only the close's answered record is written. |
| Before the checkpoint, its synchronization of the ticket's branch finds the ticket's branch or the primary moved on the remote | `external_change` or `merge_required`; nothing merged into the ticket's branch or the primary, nothing pushed. |
| Before the checkpoint, after that synchronization, the ticket's branch is not `context` or the published primary is not `published_primary` | `external_change`; nothing more written. |
| Before the checkpoint, any other stop that is not transient (a ticket a person closed, a published branch a person deleted, a refused or failed synchronization) | The stop's code; nothing more written; the close ended. |
| A transient stop before or after the checkpoint: `busy`, `poll_yielding`, `transport_unavailable`, `cancelled`, a key the session cannot use (`unlock_required`, `unlock_failed`, `no_selected_key`, `key_unavailable`, `key_rejected`) or a host to approve (`host_approval_required`, `host_replacement_required`) | The close stays unfinished, and the same request with the same tips continues it under every rule of this table. |
| After the checkpoint, the published primary moved | Nothing merged with what moved and nothing pushed; the close stops for the operator: the factory's request finishes with the stop's code and the closure operation is left to Manyhands' recovery in `<factory>/data`. |
| After the checkpoint, any other stop that is not transient (`recovery_required`, `push_rejected`; a stop of the cleanup after the primary was published, such as the guarded removal of a published branch a person pushed to) | Nothing merged with anything that moved; the factory's request finishes with the stop's code and the closure operation is left to Manyhands' recovery; a primary already published keeps the closure. |

In every row but the transient one, no synchronization reservation of the close is left held, so the repository's next poll is not answered `busy` because of it; a close that ended before its checkpoint leaves no operation unfinished, and the next poll answers `ok`. Whether a close left its operation unfinished is part of its answer (K-13).

K-2. **The factory's close.** A library call, for the dispatcher only, that takes a request ID, the clone's root, a ticket and the tips, and runs through the ordinary request boundary with the command `ticket close`, the tips in its request's input and digest, and no confirmation: the binding's own consent stands in for one (the operator's standing consent, PRD decision 2). `ticket close` from every front end still needs its confirmation. A request not yet begun previews the close; a preview that is blocked (a ticket already closed, an unfinished operation in the way) answers its blocker's code, writing nothing; a preview whose ticket branch tip is not the tips' `context` answers `external_change`, writing nothing; otherwise it confirms the preview's expectation through K-1. The same request ID returns the stored answer of a finished request, and continues an unfinished one with the tips its input carries. It answers with the envelope `ticket close` answers with.

K-3. **The store.** A fourth migration, `rails`, keeps: each run's action and its result and reason, whether the dispatcher is ending it and why (`timed_out` or `stopped`), and whether it reached the host; the steps `acting` and `clearing`, the run kind `clear`, the owed write kind `close`, and the outcome `cleared`; the ends `timed_out`, `stopped` and `rate_limited`; a ticket's stuck mark (the run and the reason, `max_runs` or `no_commits`) and the run after which its runs are counted; each worker's backoff (reason, from when and until when); the notices told, by subject and recipient, and each notice's last attempt and whether it failed; the notices owed until told; the clear requests, with what the command listed and their results; and the operator's resolutions of parks. A store of Cycle 06b's migrates once, keeping every row: Cycle 06b's notices stay told to the operator, its ended runs reached the host as Cycle 06b's ruling 5-1 counts them, and its unended runs at `running` or a later step reached it. `factory run` and `factory clear` migrate the store; `factory status` reads a store not yet migrated as holding none of this Cycle's records.

K-4. **Actions after a run.** A run whose outcome is `published` reads the ticket's status in its file at the published branch tip and the action the repository's workflow, as approved for the tick, attaches to it. With no action it goes on to letting go as in Cycle 06b. With one it goes to step `acting`, with the action recorded in the same step, and does it: `notify` tells the ticket's person (K-7) with the reason `notify` and lets go of the ticket (K-6); `close` is K-5. With no approved workflow for the repository at the tick it waits at `published`, told once under `run:` with `workflow_missing`. The action is decided once for a run and never again, so a restart repeats no action. No run whose outcome is not `published` acts.

K-5. **The close action.** At `acting` with `close`, holding the repository while it works on it, and checking the lock before every publication and before the close (Cycle 06's obligation 6):

1. The repository is polled and recorded.
2. The published ticket branch and the published primary are brought into the ticket's branch, the worker record is removed (decision 6), and the branch is published with Cycle 06b's factory synchronization, as often as Cycle 06b's rules allow in a tick, until the branch equals its published copy, contains the published primary and names no worker. A conflict bringing in, or `remote_branch_deleted`, hands the ticket back (K-6) with that reason; `ticket_closed` gives the result `closed_elsewhere`; a primary that moves at every sending leaves the run at `acting`, told once under `run:` with `primary_moving`.
3. T is the ticket's branch tip and P the published primary's. The approval check runs against them with the store's records, read after (1) and (2), and the tick's approved workflow. A void approval hands the ticket back with the void's reason.
4. An approval that holds owes the close under a new request ID with T and P, then sends it (K-2). After every answer the repository is polled and recorded before any later check (Cycle 06's obligation 3), and K-13 says what each answer does.

The dispatcher never closes a ticket whose approval was not checked against the tips the close was given.

K-6. **Handing back and letting go.** A ticket is handed back when its approval is void, its close was refused before its checkpoint (K-13), or its preliminary publication met a conflict or a deleted published branch: its person is told with the reason (decision 3), the run's action records it, and the run goes to letting go. Letting go (Cycle 06b's K-11) lets go of the ticket whatever the agent's `take` says when the run notified, handed back, stopped its close (K-13) or made the ticket stuck (K-8): the worker record is removed and published and the hold released, as for a flagged ticket. The ticket's status is never written by the dispatcher.

K-7. **Notices about tickets.** A ticket's person is its assignee, read from its file at the published branch tip or, when that branch is gone, at the published primary, else the owner of its queue in the repository's workflow as approved for the tick, else the operator; an assignee or owner that is not a valid identity is passed over; a ticket whose file is at neither is told to the operator. Recipients are resolved when a notice is told, not when it is owed; a person whose identity is the operator's is told once, as the operator, whatever the subject. The table below says who is told of what; each recipient of a subject is told once per reason. The notice command runs once per recipient with `MANYHANDS_NOTICE_RECIPIENT` naming them (Cycle 06's notices). Notices caused by a step are written in the step's store transaction and told from the store until every recipient is told; flags, parks and stuck tickets are told from the ticket's state at every tick. A notice is recorded told, and its owed row removed when every recipient is told, in one transaction after its command. All notices of a tick, owed or from state, are told in one order: those never attempted first, oldest first, then those whose last attempt failed. One tick spends at most 60 s on notice commands, measured by the time the commands' waits take, and starts no command with less than its 30 s limit left. Before each notice the dispatcher checks for a stop request or a Ctrl-C made since the telling began and for a lost lock; any of them ends the telling for the tick, a stop request keeping its kind. No notice carries a path, ref name, commit ID or system text.

| Subject | Told to | Reasons |
| --- | --- | --- |
| `flag:<repository>:<ticket>:<run>` | the person and the operator | the flag's reason (Cycle 06b) |
| `park:<repository>:<ticket>:<run>` | the person and the operator | the park's reason (Cycle 06b) |
| `stuck:<repository>:<ticket>:<run>` | the person and the operator | `max_runs`, `no_commits` |
| `notify:<repository>:<ticket>:<run>` | the person | `notify` |
| `handback:<repository>:<ticket>:<run>` | the person | the approval check's void reasons; `close_refused`; `conflict`; `remote_branch_deleted`; the code of a close that ended before its checkpoint |
| `close:<repository>:<ticket>:<run>` | the operator | the close's answer code, for a stopped close or a closed ticket whose cleanup stopped (K-13) |
| `clear:<repository>:<ticket>:<request>` | the operator | `park_unresolved`, `conflict`, or a write's answer code |
| `worker:<worker>` | the operator | `host_failed` (K-8) |
| `record:<repository>` | the operator | `record_failed` (K-14) |
| `run:`, `skip:`, `pause:`, `poll:`, `dispatcher` | the operator | as in Cycles 06 and 06b; `run:` adds `workflow_missing`, `primary_moving` and the code of a close sent again at a later tick |

K-8. **The rails.** `factory.toml` takes `run_timeout_minutes` (1 to 1440, default 180), `max_runs` (1 to 1000, default 15) and `rate_limit_backoff_minutes` (1 to 1440, default 30); a value of the wrong type is `wrong_type` and one outside its range `out_of_range`. A worker host's run gains `end(&mut self, grace)`, which asks the host to end the run's harness now and never blocks; a run's end gains `RateLimited`, the host's report that the harness's rate limit ended the run.

- **Reaching the host.** A run reached the host when its harness ran: when it ends `exited`, `interrupted`, `timed_out`, `stopped`, `rate_limited`, `failed:harness_failed` or `failed:pack_failed`, as Cycle 06b's ruling 5-1 counts it. A run whose `start` failed, or which ended `not_started`, `failed:prepare_failed` or `failed:not_this_run`, did not.
- **Timeout.** A run at `running` whose window began at least the timeout before the dispatcher's clock, checked at every tick and every one-second step, is ended once with a grace of 60 s, its ending recorded as `timed_out`; its end is `timed_out` whatever the host reports, unless the host reports `RateLimited`, and its work is checked and published as any run's.
- **Counting** (decision 5). A ticket's counted runs are its runs of kind `run` that reached the host, after the run its last clear of a stuck mark named, whose end is not `rate_limited`. A counted run made no commit when its outcome is `no_change` or its end is `interrupted`, `timed_out`, `stopped`, `failed:harness_failed` or `failed:pack_failed`. A run that did not reach the host, and `release`, `clear` and `rate_limited` runs, count for nothing.
- **Stuck.** When a run of kind `run` reaches letting go, unless the ticket is closed, and the ticket's counted runs are `max_runs` or more (`max_runs`), or its last two counted runs made no commit (`no_commits`), the ticket is marked stuck with the run and the reason, let go (K-6) and told (K-7); no worker takes a stuck ticket (Cycle 06).
- **Backoff.** When a worker's run of kind `run` ends `rate_limited` (`rate_limited`), or a worker's second run of kind `run` in a row ends with its host failing to start it (its `start` failed, or it ended `failed:prepare_failed`) (`host_failed`, told once under `worker:`; a `not_started` run is neither such a failure nor breaks the row), the worker's backoff is written in that step's transaction, from the earlier of the run's end and the dispatcher's clock, for `rate_limit_backoff_minutes`, and never computed again. A worker in backoff begins no run; it keeps the ticket it holds. A run that reaches the host forgets the `worker:` subject.

K-9. **`factory stop --now`.** A `stop_now` request, taken at a tick, a one-second step or between notices, ends every run at `running` once with a grace of 60 s, its ending recorded as `stopped`, and the dispatcher then stops as for `stop` (Cycle 06b's R-25: no run begins, and it stops when none is at `running` in a repository `factory.toml` lists). A `stop_now` taken with a `stop`, or while a stop is draining, does the same. A run so ended ends `stopped` (unless its host reports `RateLimited`), its work is checked and published, and it counts as one that made no commit.

K-10. **`factory clear --id <ticket>`.** The command takes a ticket's ID (a ULID), refuses `--repo`, takes no lock and reads no key. An undeterminable factory directory answers `invalid_path`, as `factory status` does. It finds the ticket in the store across every repository the store holds, listed in `factory.toml` or not: none, or no store, answers `item_not_found`. For each repository that holds it, it lists what can be cleared and the run each belongs to; nothing to clear answers `already_applied`; otherwise it records a clear request with that list and answers `ok` with the ticket, its repositories, the list and the request's ID (decision 2). The dispatcher takes every clear request at each tick after paying owed writes and polling, whenever it was made. The table is closed and states outcomes; how the dispatcher reaches each is Task 10's design checkpoint.

| The command listed, and the dispatcher finds | Required outcome |
| --- | --- |
| A ticket with an unended run the request did not list, in a repository the dispatcher's `factory.toml` lists (other than its own clear run) | The request waits untaken until that run ends. A run of a repository no longer listed that owes a write is neither listed nor waited for. |
| A ticket whose clear run is unended | The request waits; when that run ends, the request is finished with its result if it listed nothing that run did not, and otherwise taken in turn. |
| Otherwise | A run of kind `clear`, with no worker, at step `clearing`, which clears each listed part that is still so, in this order, recording each part done so that a restart goes on from the next, then ends with outcome `cleared`. |
| A flag of a listed repository, the same run's | The run's refs deleted; the flag removed. |
| A conflict park of a listed repository, the same run's, whose worktree in the factory clone is on the ticket's branch with no merge in progress, no conflict and no change other than ignored files, and whose branch contains the run's kept tip (or the park was before a run and has no kept tip) | The published branches brought in, the branch's tip recorded as the operator's resolution, the branch published with the factory's synchronization, the worker record removed and published, the run's refs deleted, the park removed (decision 7, Cycle 06b's obligation 2). A conflict bringing in keeps the park (`conflict`). |
| The same conflict park, its worktree or branch not as above | The park stays; nothing is published; the operator is told `park_unresolved`. |
| A park for `ticket_closed` or `remote_branch_deleted` of a listed repository | The run's refs deleted and the park removed in the store only; nothing published (decision 7). |
| A stuck mark of a listed repository | The mark removed; the ticket's runs counted after its latest run. |
| A waiting run of a listed repository: still at `returned`, its `pack_out` owed and failing, with no unpaid write | Ended `failed:cleared` with outcome `no_change`, its refs deleted, the worker record removed and published, the hold released (Cycle 06b's obligation 8). |
| A run of a repository `factory.toml` no longer lists, with no unpaid write, at any step | Ended `failed:cleared` with outcome `no_change`, its refs deleted and the hold released in the store only (Cycle 06b's obligation 8). A run that owes a write is not listed. |
| A flag, park or stuck mark of a repository `factory.toml` no longer lists | Removed in the store only, the run's refs deleted. |
| A listed part no longer so (another run, or the run moved on) | `nothing_to_clear` for that part; nothing of it changed. |

"Listed" is the dispatcher's `factory.toml` when the clear run works. Each write of a clear has Cycle 06b's K-12 effect for that write. Each part's subject (`flag:`, `park:`, `stuck:`) is forgotten for every recipient when that part is cleared, and `run:` when every part is (Cycle 06b's obligation 4). The request's result is `cleared` when each part is cleared or `nothing_to_clear` and at least one is cleared, `nothing_to_clear` when every part is, and otherwise the first part's other result (`park_unresolved`, `conflict`, or a write's answer code); the event `cleared` says so.

K-11. **`factory status`.** The status adds: each unended run (run, repository, ticket, worker, agent, kind, step, when it began, the seconds since, and the ticket's counted runs and last result); each ticket the store marks flagged, parked or stuck, with the mark's run and reason, its counted runs and its last result; each worker in backoff, why and until when; each pending clear request; the told notices with their recipients; and, for a repository skipped as `clone_changed`, the code of the change (K-14). `--id <ticket>` adds the ticket's detail: its repositories, holder, flag (run, rule, reason and subject), park (run, reason and path), stuck mark, counts, and its runs, newest first, at most 50, each with its end, outcome, action, action result and reason; a ticket the store does not hold answers `item_not_found`. `--watch` reads the status again every second and prints it each time it changed, apart from its elapsed seconds, until Ctrl-C, which ends it with `ok`; a reading that is not `ok` is printed and ends it with its code; with `--json` each print is one envelope on one line. The status, `--id` and `--watch` take no lock and write nothing.

K-12. **`--once`, `--until-idle` and the texts.** The library's loop can stop after one run: it begins at most one run of kind `run`, and stops once that run has ended, through its action and letting go (stop reason `once`); a run of that kind that ended without reaching the host does not count, and the next is begun in its place. Or when idle: at the end of a tick at which no worker chose a ticket, no worker is in backoff holding a ticket, no clear request is untaken, every owed notice was attempted at the tick, and every unended run or clear waits on a reason told under `run:` or `clear:` (stop reason `idle`). Both stop as a stop request does. The CLI's `factory run --once` and `--until-idle` still answer `command_unavailable`, now saying they arrive with Cycle 07, which gives the factory its worker host. `factory status --watch` and `--id` and `factory stop --now` work, and every message, help text, schema description, contract row and test text that said one of them arrives with Cycle 06b, or that `--now` stops as `stop` does, is rewritten.

K-13. **The close's answers and restart.** After every answer of the factory's close (K-2) the dispatcher polls and records the repository (Cycle 06's obligation 3) and reads two states: the ticket at the published primary, where a closure whose `closed_by` is the dispatcher's identity is this close's and any other a person's; and whether the close left its closure operation unfinished, which its answer carries. The row is chosen by those states first and the code second; the table is closed. Owed closes and clears are sent again under their recorded IDs before any poll, as Cycle 06b's owed writes are. A restart finds a run at `acting` with its action recorded and goes on from there: an unpaid close is sent again under its ID with its tips, and a close not yet owed is prepared again from the poll. A run of kind `clear` at `clearing` goes on from the first part not yet recorded done. A run the dispatcher was ending when it stopped ends with the recorded ending, not `interrupted`. Whenever the close leaves its operation unfinished and is not owed, the operator is told once under `close:` with the code.

| The published primary shows, the close left, and it answered | Effect |
| --- | --- |
| Closed by this close; nothing unfinished | Paid; the action's result is `closed` and the event `closed` printed; letting go releases the hold. |
| Closed by this close; its operation unfinished (a cleanup that stopped); a transient code (K-1) | Owed; sent again under the same request ID at the next tick, told once under `run:`. |
| Closed by this close; its operation unfinished; any other code | Paid; `closed`; the request finished, the operation left to the operator, who is told under `close:`. |
| Closed by a person | Paid; `closed_elsewhere`; letting go releases the hold. |
| Not closed; a key the session cannot use (`unlock_required`, `unlock_failed`, `no_selected_key`, `key_unavailable`, `key_rejected`) | The dispatcher stops, as for Cycle 06's polls; the close stays owed and continues when sent again. |
| Not closed; another transient code (`busy`, `poll_yielding`, `transport_unavailable`, `cancelled`, `host_approval_required`, `host_replacement_required`), the first time it is sent or a later time | Owed; sent again under the same request ID at the next tick (decision 4), told once under `run:` with the code; a `cancelled` that answers again for a close owed at an earlier tick is the last row's. |
| Not closed; nothing unfinished (the close ended before its checkpoint) | Paid; the ticket is handed back (K-6) with `close_refused` for `external_change`, `merge_required` and `reconfirmation_required`, and with the code otherwise. |
| Not closed; its operation unfinished; any other code (a stop after the checkpoint, or one not listed) | Paid; never sent again (`MH-DISPATCH-004`); the result is `close_stopped` with the code; the request finished and the operation left to the operator; the run goes to letting go. |

K-14. **The carried findings.** (1) A repository whose recording fails on Git at two ticks in a row, at the tick's recording or a run's, tells the operator once under `record:<repository>` with `record_failed`, forgotten when a recording succeeds. (2) `factory setup` checks the host pin of a repository already set up as it does a new one's: an unpinned host asks for consent; a host that presents another key answers `host_replacement_required` with a message naming the command that replaces the pin in the factory's data; setup never replaces a pin itself. (3) `factory status` gives a `clone_changed` repository the code of the change. (4) Notices are bounded and checked between (K-7). (5) `factory setup` checks for Ctrl-C before it sends a recorded poll again, and keeps the poll's row when it stops there. (7) The RFC's pause list says what the code does: `unreadable` applies when the governing repository's clone is missing, not registered or changed.

K-15. **Events.** `factory run` prints the new events `closed`, `handed_back`, `close_stopped`, `stuck`, `ending_run`, `backing_off` and `cleared`, each as one line and, with `--json`, one JSON object per line with the members the design gives, and the stop reasons `once` and `idle`. Events, like notices, carry no path, ref name, commit ID or system text.

## Acceptance And Exit Evidence

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A-1 | K-1: every row of the close's table, over the publication seam | Library table, test-first (Task 1) | planned |
| A-2 | K-2: the factory's close needs no confirmation while `ticket close` still does, refuses a preview that is not T, returns a stored answer, and continues an unfinished close with its tips | Library table, test-first (Task 2) | planned |
| A-3 | K-3: a Cycle 06b store migrates once and keeps its rows; the new records | Migration and records tests (Task 3) | planned |
| A-4 | K-8: the three keys parse with their defaults and refuse wrong types and ranges; `end` and `RateLimited` reach the test hosts | Config table and host tests (Task 4) | planned |
| A-5 | K-7: who is told, once per recipient and reason; recipients resolved at telling; owed notices survive a stop; the budget, the order and the checks between notices | Dispatcher table with an injected notice sender (Task 5) | planned |
| A-6 | K-4, K-6: the `notify` action; no action without a publication; letting go whatever the take | Run table (Task 6) | planned |
| A-7 | K-5, K-13: the close action through each answer, void approvals, a person's later field or comment that keeps the approval, conflicts, restart | Run table, test-first (Task 7) | planned |
| A-8 | K-8, K-9: timeout, maximum runs, two runs with no commit, what counts, backoff after a rate limit and after host failures, `stop --now` | Rails table with the skewed clock (Task 8) | planned |
| A-9 | K-10: the command's answers and request | CLI tests (Task 9) | planned |
| A-10 | K-10: every row of the clear's table, and restart | Run table, test-first (Task 10) | planned |
| A-11 | K-11, K-14 (3): status members, `--id`, `--watch` | Library and CLI tests, golden and schema (Task 11) | planned |
| A-12 | K-12, K-15: `--once`, `--until-idle`, each event's line and JSON members, and no text promising Cycle 06b | Loop and event tests, CLI tests, a grep (Task 12) | planned |
| A-13 | K-14 (1, 2, 5) | Dispatcher and setup tests (Task 13); (4) is A-5's and (7) is A-16's | planned |
| A-14 | The ticket's acceptance: the library end-to-end test with a fake harness through review, approval and close, with a void approval and a close refused because the ticket moved | `review_approve_and_close` (Task 14) | planned |
| A-15 | The ticket's acceptance: one SSH case in which the dispatcher publishes and closes | `factory_publishes_and_closes_over_ssh` in `remote_polling` (Task 15) | planned |
| A-16 | The RFC, the Git workflow RFC and the CLI contract say what the code does (D-1 to D-3, K-14 (7)) | Amendments checked against tests and lines (Task 16) | planned |
| A-17 | AGENTS.md's gates | Static gates, fast tier, the SSH targets the table selects, `git merge-tree` (Task 17) | planned |

## Product-Owner Decisions

Decisions 1 to 3 of 2026-12-09, answering the planning questions; decisions 4 to 7 of 2026-12-09, answering the first review's questions; decisions 8 and 9 of 2026-12-09, the approval and the authorization:

1. **One Cycle** (2026-12-09). The close and notify actions, notices to people, the rails, `stop --now`, `factory clear`, `factory status --watch` and `--id`, `--once` and `--until-idle`, the carried findings and the SSH case stay in this Cycle. Chosen over a split into 06c and 06d.
2. **`factory clear` is a request to the dispatcher** (2026-12-09). The command checks the ticket and records a request in the store, as `factory stop` does; the dispatcher, the clone's only writer, carries it out at its next tick or start, publishing a park's resolution with the key it holds. Chosen over a clear that works directly with the factory stopped, and over both.
3. **A hand-back leaves the status** (2026-12-09). On a void approval or a refused close the dispatcher tells the ticket's person the reason and lets go of the ticket, removing and publishing the worker record, and writes no status; a person approves again or closes by hand. Chosen over a hand-back status named in the workflow.
4. **A close is judged by its effect, and its transient stops are sent again** (2026-12-09). A close whose publication of the primary was published has closed the ticket, and a cleanup that stopped afterwards is told to the operator; `busy`, `poll_yielding`, `transport_unavailable` and `cancelled` before that publication are sent again under the same request ID, which continues the same close; only `recovery_required`, `push_rejected`, a primary that moved after the close's last check and unlisted answers stop it for the operator. Chosen over stopping on every answer but a finished close.
5. **The rails count runs that reached the host** (2026-12-09), as Cycle 06b's ruling 5-1 does: a run that failed to prepare or start, and `not_started`, `rate_limited`, `release` and `clear` runs, count for nothing; a run that ended timed out, stopped, interrupted or failed counts as no commit; a ticket its run closed is never made stuck; and a worker whose host fails to start twice in a row backs off as after a rate limit, the operator told once. Chosen over counting every run.
6. **The worker record is removed before a factory close** (2026-12-09), in the close action's preliminary publication, so the closed ticket on the primary carries no worker (`MH-FIELD-004`). Chosen over keeping it as a Known Limit.
7. **A park clears only with its kept work** (2026-12-09). A conflict park clears only when the ticket's branch contains the run's kept tip, otherwise `park_unresolved`; a park whose ticket was closed or whose published branch a person deleted is cleared in the store only, publishing nothing. Chosen over publishing whatever the branch holds.
8. **Approval** (2026-12-09). The owner approved the three documents at revision 4 (Cycle document `9113fb70`, design `780365b2`, plan `fcfc7f75`); the consent for the factory's close at its binding, so that it needs no confirmation while `ticket close` from every front end still does (design R-5); the named edits E-1 to E-16 of the design, with the classes E-9 and E-10 named in the ledger by Task 0 and limited to adding this Cycle's names or the person's notice; and subagent-driven execution, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 1, 2, 7 and 10 and the final review.
9. **Implementation authorized** (2026-12-09).

## Known Limits

- **No worker in production.** `factory run` still gives the dispatcher no host, so none of the actions or rails runs in production until Cycle 07.
- **A close that stops after its checkpoint** (a primary that moved after the close's last check, `recovery_required`, `push_rejected`) is told to the operator and not retried; its closure operation waits in `<factory>/data` for Manyhands' recovery, and the repository is skipped until then (Cycle 06's `recovery_required` skip). `operation resume` there continues it as a person's close does, merging what moved without the approval check; `operation abandon` changes no Git state, so after it the operator resets the clone's primary and ticket branch to their published tips with Git before the ticket is approved again.
- **A person's push to the ticket's branch after the close's synchronization** and before its cleanup makes the guarded removal of the published branch stop; the ticket is closed and published, the operator is told, and the person's commit stays on the published branch of a closed ticket.
- **A run of a repository `factory.toml` no longer lists that owes a write** stays at its step until the repository is listed again; a clear neither ends it nor waits for it.
- **A park cleared in the store only** (`remote_branch_deleted`) leaves the run's work that was brought in before the park on the clone's ticket branch; a person who publishes the ticket's branch again later brings it back with the next publication.
- **Notices are told at least once.** A stop between a notice's command and its record tells it again.
- **The timeout uses the dispatcher's wall clock,** as Cycle 06b's run window does: a clock that steps forward ends runs at `running` as timed out, and one that steps back delays the timeout. A backoff is written once, when its run ends, from the earlier of the run's end and the clock.
- **Backoff is per worker:** the workers of one harness login each meet a rate limit before backing off.
- **A handed-back ticket keeps the close status** until a person approves again or closes it by hand (decision 3).
- **A clear takes effect only while a dispatcher runs;** until then `factory status` lists it as pending.
- **Stuck counts a ticket's runs across its agents,** so an implementer's and a reviewer's runs with no commit in a row make it stuck.
- **`--watch` reads the store every second** for as long as it runs.
- **A stop request is seen at every one-second step and before each notice,** but a tick that checks and publishes a large run still delays it.
- **Refused runs' packs** stay in the clone until `factory clear` deletes their refs; no aggregate disk bound applies (Cycle 07 bounds each pack).
- **Cycle 06b's other Known Limits stand.**

## Open Questions

None. The owner answered three on 2026-12-09 at planning (decisions 1 to 3) and four after the first review (decisions 4 to 7), approved the documents and the consent change of R-5 (decision 8), and authorized implementation (decision 9).

**Notes for other records at approval** (the planning skill's step 9): Cycle 07's ticket (vh-pwd36) and Cycle 07b's ticket (vh-d0s9y) get a note with this Cycle's obligations on them; the Wave 07 document's Cycle 06c section names this Cycle's documents.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | The library's close binds no commit IDs with a remote, and its own synchronizations may merge (Cycle 06b's F-14) | settled | K-1: the close takes tips and refuses divergence | `src/repository/promotion/observe.rs:1411-1421`; `src/repository/remote/sync.rs:6376-6390` |
| Planning | The repository's lease cannot be held from the factory | settled | Departure: tips instead of the lock | `src/repository/coordination.rs:140` |
| Planning | Split, clear's protocol, the hand-back's status | decision | Decisions 1 to 3 | AskUserQuestion, 2026-12-09 |
| Planning | Interfaces shared with Cycles 07 and 07b | settled | Agreed with the Cycle 07 session: `end` and its landing order, `RateLimited`, the three keys, the flags | Cross-session messages, 2026-12-09 |
| Planning | All six carried Minors still hold | settled | K-14 | `src/factory/dispatcher.rs:1622-1631`, `setup.rs:736-740`, `pause.rs:205-216` |
| Review 1, source and feasibility | 1 Blocking, 9 Important, 11 Minor: the factory's close cannot pass the confirmation gate as written; the child's error holds its reservation; settings do not reach the children; intermediate commits that do not compile; unnamed test edits; test rows that cannot pass | settled | Parts A and B rewritten; tasks split and reordered; E-10 to E-16; test rows restated | Review of revision 1, 2026-12-09 |
| Review 1, contract and consistency | 2 Blocking, 13 Important, 17 Minor | settled, and decisions 4 to 7 | K-10 rewritten (search, start rule, what is cleared); Cycle 06's obligations 3 and 6 in K-5; K-11 per `MH-OPS-001` and `MH-TRUST-002`; D-3; A-12 for events; restated Known Limits | Review of revision 1, 2026-12-09 |
| Review 1, adversarial | 4 Blocking, 12 Important, 6 Minor: the close's primary publication merged a primary that moved after the check; a resend after the checkpoint bypassed the tips; a clear could end runs that owe writes; a closed ticket could be reported stopped | settled, and decisions 4 to 7 | K-1 (4), K-2's resend, K-10's waiting runs, K-13 judged by effect; notices resolved at telling, bounded per command, ordered; rails per decision 5 | Review of revision 1, 2026-12-09 |
| Review 2, scoped | 1 Blocking, 3 Important, 13 Minor: the factory's close cannot skip confirmation through the command; prepare failures counted as reaching the host; notices from state starve the owed ones; intermediate commits that break `brief_one` | settled | K-2's binding consent; K-8's reaching the host; K-7's one order; E-11 applied with each event; the minor fixes | Review of revision 2, 2026-12-09 |
| Review 2, adversarial | 3 Blocking, 9 Important, 7 Minor: a delisted run at `running` that no clear can take; person notices never told when the published branch is gone; closes left unfinished or continued without tips; effects misread from the envelope; the backoff clamp; the clear's take rule and its worker | settled | K-1, K-13 and K-10 restated as tables of required outcomes with design checkpoints; K-7's person from the published primary; K-13 reads the published primary; K-8's backoff written once; Known Limits for a close stopped after its checkpoint and a store-only park | Review of revision 2, 2026-12-09 |
| Review 3, scoped with an adversarial lens | 1 Blocking, 6 Important, 9 Minor: K-1 and K-13 disagreed on a key the session cannot use; K-13 chose rows by code where codes overlap; K-1 had no rows for most stops after the checkpoint; a cleanup stop left the close unfinished for good; `not_started` runs triggered the host backoff; a delisted run that owes a write blocked a clear forever; the undeterminable-directory tests would read the real factory directory | settled | Revision 4: key and host codes transient in K-1; K-13 by state (closed where, operation left), with `close:` told whenever one is left; K-1's rows after the checkpoint; the backoff counts start and prepare failures only; K-10's waiting counts listed repositories; the directory tests in-process; the minor fixes | Review of revision 3, 2026-12-09; revision 4 not independently reviewed |
