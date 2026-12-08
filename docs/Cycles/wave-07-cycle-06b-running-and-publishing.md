---
id: 01M9BVVSK8RQ1N5RHNAC4R2MWA
title: 'Wave 07 Cycle 06b: The Dispatcher Runs Workers: Exchange, Guard And Publishing'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06b: The Dispatcher Runs Workers: Exchange, Guard And Publishing

Ticket: vh-ydygm (`01M998ZXJGAAEKNPAT1NB1WRF9`), branch `manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 06b design](../plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-design.md). Plan: [Cycle 06b implementation plan](../plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-implementation.md).

Status: **draft**, revision 1, 2026-12-08. Not yet independently reviewed. Nothing in it has been run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 and 2.

## Purpose And Authority

This is the seventh Cycle of Wave 07, and the second of three that build the dispatcher (decision 1). Cycle 06 (vh-eqzn3, merged at `a0905bbb`) built the factory directory, the store and its records, `factory setup`, choosing work and a resident `factory run` that polls, records and chooses but starts no worker. This Cycle runs a worker on a ticket and handles what it returns: the worker record, the exchange of packs, a worker host and a harness behind interfaces with a fake harness for tests, the guard, recording, bringing the worker's tip into the ticket's branch, adopting new tickets, publishing, flags and parks, letting go of a ticket, and restart recovery of runs, with the test seam for publication. Cycle 06c (vh-0z35y, `01M9BTJTH2JDEB6X5H54W11P45`) then adds the `close` and `notify` actions, notices about tickets to their people, the rails, `factory stop --now`, `factory clear`, `factory status --watch` and `--id`, and the one SSH case. Cycle 07 (vh-pwd36) supplies the sandbox and the real harnesses behind this Cycle's interfaces.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 06 amend it: decisions 2, 5, 6, 7, 11, 12 and 13; sections "The dispatcher" (Before a run, After a run steps 1 to 4 and the part of step 5 that lets go of a ticket, Restart), "The guard", "Conflicts and parked tickets", "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-FIELD-004` (the worker record), `MH-DISPATCH-001` (one worker per ticket, the worker's copy brought up to date), `MH-DISPATCH-002` (agents publish only through the dispatcher), `MH-DISPATCH-003` (nothing from a refused run is published; its commits are kept), `MH-DISPATCH-006` (a parked ticket stops no other ticket), `MH-TRUST-002` (recoverable, without silent loss).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on, and the obligations they leave it: Wave 07 Cycle 06 (vh-eqzn3, document `01M999J779MM7KKNHYNEGR7VHZ`, "Explicit Exclusions And Downstream Obligations": obligations 1 to 7, and decision 9, the test seam); Cycle 05 (vh-j4qek, document `01M967SK60272SECG4R0XMZ0Y1`: obligations 2, 3, 5, 6, 9 and 12, and decision 19); Cycle 03 (vh-fz92n: local-only registrations, which workers use); Cycle 01 (vh-9h0d1: the worker record's keys and their problems).
6. The [Git workflow RFC](../RFC/git-workflow-and-conflict-recovery.md), which this Cycle amends for the factory's synchronizations (design D-3).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 06 |
| Ticket branch holds current main | Yes: `origin/main` `2910dadd` merged into the branch as `caee8b3c` on 2026-12-08 (merged, not rebased; pushed). Task 0 merges main again |
| Dependencies | vh-eqzn3 (Cycle 06), closed and merged at `a0905bbb` on 2026-12-08, its documents promoted (main `2910dadd`). vh-ydygm is ready |
| Shared files | Cycle 06's `src/factory/{dispatcher,records,store,observe,choose}.rs`; Cycle 05's `src/factory/guard.rs` (called, not changed); the library's `src/repository/transport/{operation,remote}.rs` (the test seam), `src/repository/mutation/bind/sync.rs` (the factory's synchronization) and `src/repository.rs` (the worker record, bringing a commit in, adoption) |
| Dependents | Cycle 06c (vh-0z35y) closes, notifies, applies the rails and clears; Cycle 07 (vh-pwd36) puts the sandbox and the real harnesses behind this Cycle's worker host and harness; Cycle 08 (vh-pv168) depends on Cycles 06c and 07 |
| Overlapping open tickets | none edits these files: every other open ticket branch holds only its ticket and comments (checked 2026-12-08). vh-0jn8r edits the guard's comparisons, which this Cycle calls and does not change |
| Deployments | none: no factory directory on any machine holds a run, and `factory run` starts no worker before this Cycle or, in production, after it (K-8) |

## Scope

1. **The test seam for publication** (K-1; Cycle 06's decision 9): library unit tests fetch from and push to a local bare repository through the ordinary transport code, for `poll once`, `item sync` and, in Cycle 06c, `ticket close`.
2. **The factory's synchronization** (K-2): `item sync` in a mode that never merges, through the ordinary request boundary, for the dispatcher only.
3. **The worker record** (K-3; `MH-FIELD-004`): a writer for `worker` and `worker_since`, for the dispatcher only; written and published when a worker takes a ticket, cleared when it lets go.
4. **Bringing commits into a ticket's branch, and adoption** (K-4, K-5): the dispatcher's own merges, all or nothing, and a new ticket's branch made a local context.
5. **The store's runs** (K-6): each run's steps, the refs it was given, its persisted pass, flags and parks.
6. **The exchange** (K-7): the pack in, the defensive read of the pack and ref list out, and the run's quarantine refs.
7. **The worker host, the harness and the worker's side** (K-8): the interfaces Cycle 07 implements, a test host and a fake harness, and the library steps a worker runs on its side.
8. **A run** (K-9, K-10): before it, and after it: the guard, recording, bringing in, adoption, publishing, flags, parks and letting go.
9. **Restart** (K-11): a run interrupted at any step is finished, checked first if its results were never checked, and published only from its persisted pass.
10. **Amendments** to the RFC and the Git workflow RFC (design D-1 to D-3).
11. **Tests**: library unit tests, through the test seam; no CLI change, no new integration target, no SSH case (decision 1: Cycle 06c's SSH case publishes and closes).

## Explicit Exclusions And Downstream Obligations

**Cycle 06c's** (vh-0z35y): the `close` and `notify` actions and the close that refuses when the ticket or the primary moved (Cycle 05's obligation 7); notices about tickets to their assignee or queue owner (this Cycle tells the operator only, K-10); the rails (timeout, maximum runs, stuck, backoff after a rate limit) and their `factory.toml` keys; `factory stop --now` ending runs; `factory clear` for flagged, parked and stuck tickets, including publishing the operator's resolution of a park; `factory status --watch` and `--id`, and showing runs, flags and parks in `factory status`; `factory run --once` and `--until-idle`; the Minor findings carried from Cycle 06 (comment `01M9BHBMXKRKER51560JSSVCYG` on this ticket); the SSH case.

**Cycle 07's** (vh-pwd36): the bubblewrap sandbox and the network, behind K-8's worker host; the harness profiles and the harness home, behind K-8's harness; running K-8's worker-side steps inside the sandbox; and, from Cycle 05's obligation 9, bounding the returned pack's inflated size and its delta depth before it is indexed (Cycle 05's decision 19 places that on Cycle 07; this Cycle bounds the files and the object count, K-7).

**This Cycle's obligations on Cycle 06c**, carried to its planning:

1. **Counting runs.** Each run's row ends with a result from K-6's closed list; the rails count from it, and a run that was running when the dispatcher stopped ends as `interrupted` (K-11).
2. **Parks.** A parked ticket's work is at its run's refs (K-7) and in the store (K-6); `factory clear` publishes the operator's merge from the ticket's worktree in the factory clone, adopting and publishing nothing else of the run (the run's new tickets were published at the park, K-10), and then removes the ticket's worker record and publishes that.
3. **Flags.** A flagged ticket's run refs stay until `factory clear` removes them.
4. **Letting go.** K-10's letting go is called again by the `notify` action and when a ticket is stuck.
5. **The factory's synchronization** (K-2) is the one the `close` action's preliminary publication uses; a close's own synchronization is the close's.

**An obligation on Cycle 07:** K-8's worker host runs K-8's worker-side steps in a fresh sandbox with no network, before the harness (the clone from the pack) and after it (the pack out), and reports the run's end; K-7's reading stays the dispatcher's, outside any sandbox.

**Cycle 06's obligations on this Cycle** are met as follows: 1 (records) by K-10's recording and K-6's results; 2 (comments the factory published) by K-10; 3 (fetches outside `poll once`) by K-9 and K-10, which record after every synchronization; 4 (held tickets) by K-9 and K-10; 5 (the worker's identity) by K-8; 6 (the lock) by K-9 and K-10; 7 (an agent whose `changed_since` names itself) stays a Known Limit.

**Cycle 05's obligations on this Cycle** are met as follows: 2 (the guard's inputs) by K-10; 3 (publish the worker record first) by K-9; 5 (one repository at a time) by K-10; 6 (publish exactly a persisted pass) by K-10 and K-11; 9 (the exchange) in part by K-7, the rest Cycle 07's; 12 (a person's comment) by K-10, which never infers a person's comment.

## Departures From The RFC And The Ticket

- **Parks keep the work aside** (decision 2). The RFC has a conflict while publishing leave a pending synchronization conflict that the operator resolves with Manyhands' conflict commands. A pending conflict blocks every poll, synchronization, close and promotion of its whole repository, so a parked ticket would stop the others (`MH-DISPATCH-006`). The dispatcher instead merges for itself, all or nothing (K-4), and publishes with a synchronization that never merges (K-2), so no Manyhands conflict is ever left in its clone; a conflict parks the ticket with the work at its run's refs, and the operator merges those with Git in the ticket's worktree in the factory clone before Cycle 06c's `factory clear`.
- **Quarantine refs are named by run, not by worker.** The RFC has `refs/manyhands-factory/<worker>/<run>/`; a worker's name may hold a space, which no ref name may, so the refs are `refs/manyhands-factory/runs/<run>/<ref>` (K-7).
- **The dispatcher's merges are its own.** The RFC's step 4 brings the worker's tip in "as `item sync` merges a remote copy"; this Cycle merges with the same libgit2 merge `item sync` uses, through a new library function that writes all its merges or none (K-4), and then publishes.
- **No worker runs in production yet.** The RFC's workers run in a sandbox, which is Cycle 07's. This Cycle's dispatcher runs a worker only when given a worker host (K-8), which only tests supply, so `factory run` still starts no worker, as Cycle 06 left it.
- **Obligation 9 is split** with Cycle 07, as Cycle 05's decision 19 has it (Exclusions).
- **The journal's command** stays the verb's own: the factory's synchronizations journal as `item sync`, as Cycle 06's polls journal as `poll once`; the store says which were the factory's.

## Required Contract

K-1. **The test seam for publication.** Compiled only under `cfg(test)`, and off unless a test turns it on for its own thread with a guard that turns it off when dropped. While it is on for a publication remote URL, every connection Manyhands opens to that URL (a fetch, an advertisement, a push, a push's verification and a push target's download) opens a local bare repository the test names instead, and the checks that only an SSH connection can satisfy (the connection's URL, the observed host, the one key submission and the host's trust) are answered for it; every other check runs as it does over SSH. The repository's configured remote stays an SSH URL with a user name, and its key stays selected. The SSH-harness targets that compile the library with `cfg(test)` never turn it on.

K-2. **The factory's synchronization.** A library call, for the dispatcher only, that synchronizes one item's branch through the ordinary request boundary as `item sync` does, with the request's command `item sync` and its target, but never merges: when the item's branch and its published copy or the published primary have diverged, it answers `merge_required`, before anything of a merge is recorded or prepared. Its request's digest differs from an ordinary `item sync`'s of the same item, so the same request ID sent in the other mode answers `request_mismatch`; every existing request's digest is unchanged. After `merge_required`, the dispatcher cancels the request (`cancel_request`), which frees the repository's synchronization reservation, before anything else touches the repository. No front end can send it.

K-3. **The worker record.** A library writer, for the dispatcher only, that sets a ticket's `worker` to a worker identity (`<name> <noreply@manyhands.invalid>`) and `worker_since` to a UTC time in whole seconds (`YYYY-MM-DDTHH:MM:SSZ`), or removes both, in one checkpoint commit of the ticket's file alone, with the clone's commit identity (the dispatcher's). It keeps every other key and its place, places new keys as a save places a new `queue`, refuses a closed ticket, and is finished by the same operation ID after an interruption. Nothing else in Manyhands writes the two keys; the CLI and the metadata patch still refuse them.

K-4. **Bringing commits into a ticket's branch.** A library call, for the dispatcher only, that takes a ticket and an ordered list of commits (each with its merge message) and brings each into the ticket's branch in turn: nothing when the branch already contains it, a fast-forward when the branch is an ancestor of it, otherwise a merge commit with the branch first and the commit second, with the clone's commit identity, merged as `item sync` merges (libgit2's merge, which reads the repository's merge attributes). Either every step is clean and the branch and its worktree move once to the result, or the first conflict is answered with its path and nothing moves. It needs the ticket's worktree clean, journals its result before it moves anything, and is finished by the same operation ID after an interruption.

K-5. **Adoption.** A library call, for the dispatcher only, that makes a ticket's branch at a given commit and its worktree in the clone, as a local context; a branch already at that commit, with or without its worktree, is kept and completed. The dispatcher adopts every new ticket of a run in the same step in which it writes the commit's objects, before it polls that repository again.

K-6. **The store's runs.** A new migration keeps, for each run: its step (one of `holding`, `started`, `running`, `returned`, `checked`, `passed`, `refused`, `integrated`, `published`, `parked`, `ended`), the refs it was given, the request or operation ID of each Manyhands write it owes, its persisted pass, and its result when it ends (one of `published`, `no_change`, `refused`, `parked`, `failed`, `interrupted`, `not_started`). A flagged ticket's state names the run and the refusal; a parked ticket's names the run and the conflicting path. Readers list the runs not ended. The migration applies once to a store that Cycle 06 made, and changes none of Cycle 06's rows.

K-7. **The exchange.** For each run the dispatcher writes `exchange/<worker>/in/pack`, a pack holding every object reachable from the published primary and the ticket's published branch, and `exchange/<worker>/in/refs`, one line `<id> <ref>` for each (`refs/heads/<primary>` and `refs/heads/manyhands/ticket/<ticket>`). The worker's side writes `exchange/<worker>/out/pack` and `exchange/<worker>/out/refs`, one line `<id> <ref>` per branch of its clone. The dispatcher reads the two files without following links, refuses anything that is not a regular file, a ref list over 1 MiB or 10,000 lines, a line that is not a full object ID, one space and a valid ref name under `refs/heads/`, a pack over 1 GiB, a pack whose header is not version 2 or counts over 1,000,000 objects, and a pack libgit2 refuses to index. It indexes the pack into its clone, refuses the run when a listed ref names an object the clone does not hold, and writes each listed ref under `refs/manyhands-factory/runs/<run>/`. Each refusal of the exchange flags the ticket as a guard refusal does, with a reason from a closed list. The folders `exchange/<worker>/` and `workers/<worker>/` are made with mode 0700 when a run first needs them, refusing a link or a folder others can access, and the dispatcher empties `exchange/<worker>/in/` and `out/` before each run.

K-8. **The worker host and the harness.** A worker host starts a run without blocking the dispatcher and reports its end (the harness's exit status, or a failure with its reason); a harness runs a filled prompt in a worktree. The worker's side, run by the host, is library code: it empties `workers/<worker>/` apart from its build output, makes `workers/<worker>/repo` from the pack in and its refs with the primary checked out, registers it local-only (publication off) in `workers/<worker>/data` with the worker's identity (`FactoryIdentity::worker(<name>)`, Cycle 06's obligation 5) in the clone's own Git configuration, opens the ticket's worktree, runs the harness there, and writes the pack out of every object its branches reach that the refs in do not, with their ref list. The dispatcher runs a worker only when it is given a host; `factory run` gives none in this release, so it still starts no worker (Cycle 07 gives one). A test host runs the worker's side in the test, and a fake harness makes scripted library calls in the worker's clone.

K-9. **Before a run.** For each worker that Cycle 06's choice gives a ticket and that has no run, holding that repository from the poll to the run's start: poll the repository and record what it brought; check that the choice still stands; begin the run's row and hold the ticket in the store; write the worker record unless the published ticket already names this worker, and publish it with K-2, checking the lock before the publication; record the commits it published as the dispatcher's; record the published primary and ticket branch as the refs given; write the pack in; fill the agent's prompt; and start the run. A synchronization that answers `merge_required` is cancelled, the repository is polled and recorded again, and the step is tried again, at most three times in one tick; any other failure ends the run as `not_started`, keeps the hold, and tells the operator. A dry run starts nothing.

K-10. **After a run.** When the host reports a run's end, holding that repository until the run is published, flagged or parked: read and index the exchange (K-7); run the guard with the refs given, the refs returned as the worker listed them, the run's start and end at the clock's full precision, the item IDs the index knows with those of every persisted pass not yet published, the worker's identity, and the workflow and agent definition in force when the check runs. A refusal flags the ticket (with the rule and reason), keeps the run's refs, lets go of the ticket and tells the operator; nothing of the run is published. A pass is persisted before anything else happens; then the IDs of the comment files the run added (present at the run's tip and absent from the refs given, for the ticket and each new ticket) are recorded as the factory's, then the pass's new commits with the status the run began at. Then: adopt each new ticket's branch (K-5); poll the repository and record it; bring into the ticket's branch the worker's tip, the published ticket branch and the published primary (K-4), and into each new ticket's branch the published primary, recording each merge commit as the dispatcher's; publish each branch with K-2, the lock checked before each, recording after each; on `merge_required` cancel, poll, record and bring in again, at most three times in one tick; and delete the run's refs. A conflict when bringing in parks the ticket: nothing of the ticket is written or published, the run's refs stay, the worker record stays, the new tickets are still adopted and published, the hold is released so the worker can take other work, and the operator is told. After publishing, a ticket that no longer matches any of its agent's `take` alternatives is let go: its worker record is removed and published, and the hold released; one that still matches stays held. A run that published nothing new ends as `no_change`.

K-11. **Restart.** A dispatcher that starts finds every run not ended and finishes it before it chooses work: a run before `started` ends as `not_started`, keeping its hold; a run at `started` or `running` was ended with the dispatcher, so the worker's side packs out whatever the worker's clone holds, and the run continues from `returned`, ending as `interrupted` when it published nothing new; a run at `returned` or `checked` is checked; a run at `passed` or later publishes from its persisted pass without running the guard again; `refused` and `parked` runs finish their flag or park. Every Manyhands write a run owes is sent again under its recorded request or operation ID first, as Cycle 06's decision 16 has polls sent again.

K-12. **Notices to the operator.** A flag, a park, and a run that could not start each tell the operator once, through Cycle 06's notices, under the subjects `flag:<repository>:<ticket>`, `park:<repository>:<ticket>` and `run:<repository>:<ticket>`, with the ticket's ID, short code and title filled in and a reason from a closed list; no path, ref name or OS text reaches a notice.

K-13. **Events.** `factory run` prints these new events: `run_started` (worker, agent, repository, ticket, run), `run_ended` (worker, run, result), `published` (repository, ticket, run, commits), `flagged` (repository, ticket, run, reason), `parked` (repository, ticket, run) and `let_go` (worker, repository, ticket). Nothing prints them in production until Cycle 07 gives a host.

## Acceptance And Exit Evidence

Planned; nothing has been run.

| ID | Requirement | Proof |
| --- | --- | --- |
| A1 | K-1 | `repository::transport::local_remote_tests::{a_poll_fetches_through_the_seam, item_sync_publishes_and_verifies_through_the_seam, the_seam_is_off_without_its_guard}` |
| A2 | K-2 | `repository::mutation::bind::sync_tests::{the_factory_sync_never_merges, the_factory_sync_has_its_own_digest, cancelling_frees_the_reservation}` |
| A3 | K-3, K-5 | `repository::factory_writes_tests::{the_record_is_written_and_removed, the_record_keeps_other_keys, a_closed_ticket_refuses_the_record, an_interrupted_record_finishes, adopting_a_branch_at_a_commit}` |
| A4 | K-4 | `repository::factory_writes_tests::{each_step_and_its_answer, a_conflict_moves_nothing, an_interrupted_bring_in_finishes}` |
| A5 | K-6 | `factory::records_tests::{runs_steps_and_results, the_runs_migration_upgrades_cycle_06s_store}`, with the named edits E-1 and E-2 of the design |
| A6 | K-7 | `factory::exchange_tests::{the_pack_in_holds_the_given_refs, the_reading_refuses, missing_objects_refuse_and_refs_are_quarantined}` |
| A7 | K-8 | `factory::worker_tests::{the_clone_is_local_only_and_commits_as_the_worker, the_pack_out_holds_only_new_objects}` |
| A8 | K-9, K-12, K-13 | `factory::run_tests::before_a_run`, a table written first, with a design checkpoint |
| A9 | K-10, K-12, K-13 | `factory::run_tests::{after_a_run_checks, after_a_run_publishes}`, tables written first, with a design checkpoint |
| A10 | K-11 | `factory::restart_tests::each_step_finishes_once`, one row per step |
| A11 | Scope 8, `MH-DISPATCH-006` | `factory::end_to_end_tests::implement_refuse_and_park`: through the test seam, a worker's run publishes; a run the guard refuses flags its ticket and publishes nothing; a run that meets a person's conflicting edit parks its ticket, and another ticket of the same repository is then taken, run and published |
| A12 | Scope 10 | The amendments D-1 to D-3 |
| A13 | AGENTS.md gates | Static gates; the fast tier; every SSH-harness target once, since the seam touches `src/repository/transport/` |

## Product-Owner Decisions

Decisions 1 and 2 of 2026-12-08, answering the planning questions:

1. **Two Cycles** (2026-12-08). This ticket runs workers and checks and publishes their work; Cycle 06c (vh-0z35y, `01M9BTJTH2JDEB6X5H54W11P45`), filed the same day, adds the `close` and `notify` actions, notices about tickets, the rails, `factory stop --now`, `factory clear`, `factory status --watch` and `--id`, the carried findings and the SSH case. Cycle 07 can start after this Cycle, alongside Cycle 06c. Chosen over one Cycle of about 17 tasks.
2. **Parks keep the work aside** (2026-12-08). The dispatcher does its own merges and publishes with a synchronization that never merges, so no Manyhands conflict is left in its clone; a conflict writes nothing of the ticket, keeps the worker's tip at the run's refs, and tells the operator, who merges it with Git in the ticket's worktree in the factory clone and then runs `factory clear`. Other tickets carry on. Chosen over conflicts scoped to their item in the library, for every front end, and over a park that stops its repository.

## Known Limits

- **No worker in production.** `factory run` gives the dispatcher no worker host, so it starts no run until Cycle 07.
- **The returned pack's inflated size and delta depth are not bounded** (Cycle 07's, Cycle 05's decision 19): this Cycle bounds the files and the object count. No worker can return a pack before Cycle 07.
- **Flags and parks are cleared only by Cycle 06c's `factory clear`,** and shown only in events and the operator's notices until Cycle 06c's `factory status`.
- **The dispatcher's merges read the repository's merge attributes,** as `item sync` does for a person, while the approval check's merge reads none: a file with `merge=union` that both sides changed merges here and may void a later approval, which a person cures by approving again.
- **Every run's pack in holds the repository's whole history,** as the RFC's Risks accept.
- **A person who resumes a factory synchronization by hand** in `<factory>/data` with `operation resume` continues it with merging, since the mode is in the request, not the operation's journal.
- **A stop request is seen only between ticks,** so a tick that checks and publishes a large run delays it (Cycle 06's loop; Cycle 06c's rails).
- **A parked ticket keeps its worker record** until it is cleared, as the RFC has it.
- **An agent whose `changed_since` names itself** wakes once after its own run publishes a change (Cycle 06's Known Limit).
- **Polls and synchronizations leave request records** (Cycle 06's decision 12), now also one per synchronization.

## Open Questions

None open. The owner answered two on 2026-12-08 (decisions 1 and 2). Approval of the documents, the named edits to existing tests and the execution method, and the authorization of implementation, are still to come.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The ticket's scope is about 17 tasks with five library changes | decision | Decision 1 | The ticket; design Part list |
| Planning research | A pending synchronization conflict blocks every poll, synchronization, close and promotion of its repository, and no verb abandons it | decision | Decision 2; Departures | design F-12, F-13 |
| Planning research | `ticket close` with a remote binds no commit IDs, so its own synchronization can take in a change pushed after the approval check | settled | Cycle 06c's scope (its ticket) | design F-14 |
| Planning research | No library function writes the worker record, brings an arbitrary commit into a ticket's branch or adopts a branch at a commit | ruling | K-3 to K-5; design R-3 to R-5 | design F-6 to F-10 |
| Planning research | The transport is SSH-only at every step, and a local remote is refused when configured | ruling | K-1; design R-1 | design F-1 to F-3 |
| Planning research | A worker's name may hold a space, which a ref name may not | ruling | Departures; K-7 | Cycle 06's decision 4 |
| Planning research | Bounding a pack's inflated size and delta depth needs a pack parser and a zlib inflater the library does not have | settled | Cycle 05's decision 19 places it on Cycle 07; Exclusions | Cycle 05's Cycle document |
| Planning research | `factory run` cannot run a real worker before Cycle 07's sandbox | ruling | K-8; Known Limits | RFC "Workers" |
