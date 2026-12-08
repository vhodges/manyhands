---
id: 01M9BVVSK8RQ1N5RHNAC4R2MWA
title: 'Wave 07 Cycle 06b: The Dispatcher Runs Workers: Exchange, Guard And Publishing'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06b: The Dispatcher Runs Workers: Exchange, Guard And Publishing

Ticket: vh-ydygm (`01M998ZXJGAAEKNPAT1NB1WRF9`), branch `manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 06b design](../plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-design.md). Plan: [Cycle 06b implementation plan](../plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-implementation.md).

Status: **draft**, revision 2, 2026-12-08. Revision 1 had three independent reviews; revision 2 is not yet independently reviewed. Nothing in it has been run.

Revision history:

- Revision 1 (Cycle document `e7d1cfa8`, design `20796a36`, plan `bb58b7c1`): first draft, after the owner's decisions 1 and 2.
- Revision 2: three independent reviews of revision 1 (source and feasibility: 3 Blocking, 13 Important, 15 Minor; contract, consistency and completeness: 3 Blocking, 18 Important, 27 Minor, 7 owner questions; adversarial: 3 Blocking, 12 Important, 12 Minor), each finding checked against the source or its authority before it was applied, and the owner's decision 3. Runs now advance at every tick (K-9), the primary is brought in before the worker record is written (K-10), a worker that fails or dies is a failed run whose work is checked (K-11), a cancelled synchronization is acknowledged before the repository is free (K-2), and every answer a run's calls can give has its effect (K-12).

## Purpose And Authority

This is the seventh Cycle of Wave 07, and the second of three that build the dispatcher (decision 1). Cycle 06 (vh-eqzn3, merged at `a0905bbb`) built the factory directory, the store and its records, `factory setup`, choosing work and a resident `factory run` that polls, records and chooses but starts no worker. This Cycle runs a worker on a ticket and handles what it returns: the worker record, the exchange of packs, a worker host and a harness behind interfaces with a fake harness for tests, the guard, recording, bringing the worker's tip into the ticket's branch, adopting new tickets, publishing, flags and parks, letting go of a ticket, and restart, with the test seam for publication. Cycle 06c (vh-0z35y, `01M9BTJTH2JDEB6X5H54W11P45`) then adds the `close` and `notify` actions, notices about tickets to their people, the rails, `factory stop --now`, `factory clear`, `factory status --watch` and `--id`, and the one SSH case. Cycle 07 (vh-pwd36) supplies the sandbox and the real harnesses behind this Cycle's interfaces.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 06 amend it: decisions 2, 5, 6, 7, 11, 12, 13, 14 and 20; sections "The dispatcher" (Before a run, After a run steps 1 to 4 and the part of step 5 that lets go of a ticket, Restart), "The guard", "Workers" (the worker's folder), "Safety rails, notices and operating commands" (notices to the operator, a failed run), "Conflicts and parked tickets", "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-FIELD-004` (the worker record), `MH-DISPATCH-001` (one worker per ticket, the worker's copy brought up to date), `MH-DISPATCH-002` (agents publish only through the dispatcher), `MH-DISPATCH-003` (nothing from a refused run is published; its commits are kept), `MH-DISPATCH-005` (flags and parks reported to the operator), `MH-DISPATCH-006` (a parked ticket stops no other ticket), `MH-OPS-001` (a worker that dies), `MH-TRUST-001` (no credential in a notice), `MH-TRUST-002` (recoverable, without silent loss).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on, and the obligations they leave it: Wave 07 Cycle 06 (vh-eqzn3, document `01M999J779MM7KKNHYNEGR7VHZ`, "Explicit Exclusions And Downstream Obligations": obligations 1 to 7, decision 9, the test seam, and decision 16, polls sent again); Cycle 05 (vh-j4qek, document `01M967SK60272SECG4R0XMZ0Y1`: obligations 2, 3, 5, 6, 9, 10 and 12, and decision 19); Cycle 03 (vh-fz92n: local-only registrations, which workers use); Cycle 01 (vh-9h0d1: the worker record's keys and their problems).
6. The [Git workflow RFC](../RFC/git-workflow-and-conflict-recovery.md) and the [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-3, D-5).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 06 |
| Ticket branch holds current main | Yes: `origin/main` `2910dadd` merged into the branch as `caee8b3c` on 2026-12-08 (merged, not rebased; pushed). Task 0 merges main again |
| Dependencies | vh-eqzn3 (Cycle 06), closed and merged at `a0905bbb` on 2026-12-08, its documents promoted (main `2910dadd`). vh-ydygm is ready |
| Shared files | Cycle 06's `src/factory/{dispatcher,records,store,observe,choose}.rs`; Cycle 05's `src/factory/guard.rs` (called, not changed); the library's `src/repository/transport/{operation,remote}.rs` (the test seam), `src/repository/mutation/{bind/sync,execute}.rs` (the factory's synchronization), `src/repository.rs` and `src/repository/mutation/bind/ticket.rs` (the worker record) |
| Dependents | Cycle 06c (vh-0z35y) closes, notifies, applies the rails and clears; Cycle 07 (vh-pwd36) puts the sandbox and the real harnesses behind this Cycle's worker host and harness; Cycle 08 (vh-pv168) depends on Cycles 06c and 07 |
| Overlapping open tickets | none edits these files: every other open ticket branch holds only its ticket and comments (checked 2026-12-08). vh-0jn8r edits the guard's comparisons, which this Cycle calls and does not change |
| Deployments | none: no factory directory on any machine holds a run, and `factory run` starts no worker before this Cycle or, in production, after it (K-8) |

## Scope

1. **The test seam for publication** (K-1; Cycle 06's decision 9): library unit tests fetch from and push to a local bare repository through the ordinary transport code, for `poll once`, `item sync` and, in Cycle 06c, `ticket close`.
2. **The factory's synchronization** (K-2): `item sync` in a mode that never merges, through the ordinary request boundary, for the dispatcher only.
3. **The worker record** (K-3; `MH-FIELD-004`): a writer for `worker` and `worker_since`, for the dispatcher only; written and published when a worker takes a ticket, removed when it lets go.
4. **Bringing commits into a ticket's branch, and adoption** (K-4, K-5): the dispatcher's own merges, written in two steps so that its store journals them, and a new ticket's branch made a local context.
5. **The store's runs** (K-6): each run's step, its end and its outcome, the refs it was given, its persisted pass, the writes it owes, flags and parks.
6. **The exchange** (K-7): the pack in, the defensive read of the pack and ref list out, and the run's quarantine refs.
7. **The worker host, the harness and the worker's side** (K-8): the interfaces Cycle 07 implements, a test host and a fake harness, and the library steps a worker runs on its side.
8. **Runs in the tick** (K-9 to K-12): each tick carries every unended run forward, then starts runs; before a run, after it, letting go, and what each answer of a run's calls does.
9. **Restart** (K-13): a dispatcher's first tick finishes every unended run, checking first what was never checked, and publishing only from persisted passes.
10. **Notices and events** (K-14).
11. **Amendments** to the RFC, the PRD, the Git workflow RFC and the CLI contract (design D-1 to D-5).
12. **Tests**: library unit tests, through the test seam; no new CLI row, no new integration target, no SSH case (decision 1: Cycle 06c's SSH case publishes and closes).

## Explicit Exclusions And Downstream Obligations

**Cycle 06c's** (vh-0z35y): the `close` and `notify` actions and the close that refuses when the ticket or the primary moved (Cycle 05's obligation 7); notices about tickets to their assignee or queue owner (this Cycle tells the operator only, K-14); the rails (timeout, maximum runs, stuck, backoff after a rate limit) and their `factory.toml` keys; `factory stop --now` ending runs; `factory clear` for flagged, parked and stuck tickets; `factory status --watch` and `--id`, and runs, flags and parks in `factory status`; `factory run --once` and `--until-idle`; the Minor findings 1 to 5 and 7 carried from Cycle 06 (comment `01M9BHBMXKRKER51560JSSVCYG` on this ticket; item 6 stays as Cycle 06's decision 16 left it); the SSH case.

**Cycle 07's** (vh-pwd36): the bubblewrap sandbox and the network, behind K-8's worker host; the harness profiles and the harness home, behind K-8's harness; running K-8's worker-side steps inside the sandbox; what `build/` and `cache/` hold; and, from Cycle 05's obligation 9, bounding the returned pack's inflated size and its delta depth before it is indexed (decision 3). This Cycle bounds the files and the object count (K-7).

**This Cycle's obligations on Cycle 06c**, carried to its planning:

1. **Counting runs.** A run's end (`exited`, `failed`, `interrupted`, `not_started`) and its outcome (`published`, `no_change`, `refused`, `parked`) are kept apart (K-6); the rails count from them.
2. **Parks.** A parked ticket's work is at its run's refs (K-7), and the store names the run and the path (K-6). `factory clear` publishes the operator's merge from the ticket's worktree in the factory clone with K-2, adopting nothing else of the run (the run's new tickets were published at the park, K-11), then removes the ticket's worker record and publishes that.
3. **Flags.** A flagged ticket's run refs stay until `factory clear` removes them; the store keeps the refusal's rule, reason and subject for `factory status --id`.
4. **Telling again.** `factory clear` forgets the ticket's `flag:`, `park:` and `run:` subjects (K-14), so a later flag of the same ticket is told.
5. **Letting go** (K-11) is called again by the `notify` action and when a ticket is stuck.
6. **The factory's synchronization** (K-2) is the one the `close` action's preliminary publication uses; a close's own synchronization is the close's.
7. **Help and messages.** `factory run --once` and `--until-idle`, `factory status --watch` and `--id`, and `factory stop --now` still say they arrive with Cycle 06b, in the CLI's messages, its help and their pinned tests; Cycle 06c rewrites them when it delivers them (Known Limits).

**An obligation on Cycle 07:** K-8's worker host runs `prepare_worker` and `pack_worker` in a fresh sandbox with no network, before the harness and after it, and reports the run's end; K-7's reading stays the dispatcher's, outside any sandbox; and the obligation 9 bounds of decision 3.

**Cycle 06's obligations on this Cycle** are met as follows: 1 (records) by K-6 and K-11; 2 (comments the factory published) by K-11; 3 (fetches outside `poll once`) by K-10 and K-11, which record after every synchronization; 4 (held tickets) by K-9 to K-11; 5 (the worker's identity) by K-8; 6 (the lock) by K-10 and K-11; 7 (an agent whose `changed_since` names itself) stays a Known Limit.

**Cycle 05's obligations on this Cycle** are met as follows: 2 (the guard's inputs) by K-11; 3 (publish the worker record first) by K-10; 5 (one repository at a time) by K-9; 6 (publish exactly a persisted pass) by K-11 and K-13; 9 (the exchange) in part by K-7, the rest Cycle 07's (decision 3); 10 (the dispatcher's exact identity) by K-3 and K-4; 12 (a person's comment) by K-11, which never infers a person's comment.

## Departures From The RFC And The Ticket

- **Parks keep the work aside** (decision 2). The RFC has a conflict while publishing leave a pending synchronization conflict that the operator resolves with Manyhands' conflict commands. A pending conflict blocks every poll, synchronization, close and promotion of its whole repository, so a parked ticket would stop the others (`MH-DISPATCH-006`). The dispatcher instead merges for itself (K-4) and publishes with a synchronization that never merges (K-2), so no Manyhands conflict is ever left in its clone; a conflict parks the ticket with the work at its run's refs, and the operator merges those with Git in the ticket's worktree in the factory clone before Cycle 06c's `factory clear`. The PRD's `MH-DISPATCH-006` is amended to match (D-4).
- **Quarantine refs are named by run, not by worker.** The RFC has `refs/manyhands-factory/<worker>/<run>/`; a worker's name may hold a space, which no ref name may, so the refs are `refs/manyhands-factory/runs/<run>/<ref>` (K-7).
- **A returned ref outside `refs/heads/` is refused** (K-7), where the guard's amendment ignores one: the worker's side lists branches only (K-8), so such a ref was put there by something else.
- **The dispatcher's merges are its own.** The RFC's step 4 brings the worker's tip in "as `item sync` merges a remote copy"; this Cycle merges as `item sync` does (libgit2's merge and its handling of a ticket's closure), through a new library call, and then publishes.
- **No worker runs in production yet.** The RFC's workers run in a sandbox, which is Cycle 07's. This Cycle's dispatcher runs a worker only when given a worker host (K-8), which only tests supply, so `factory run` still starts no worker, as Cycle 06 left it.
- **The fake harness is Rust code** that calls the library in the worker's clone, not a script around `manyhands-cli`, which a library test cannot find (agreed with the owner before drafting).
- **Obligation 9 is split** with Cycle 07 (decision 3).
- **The journal's command** stays the verb's own: the factory's synchronizations journal as `item sync`, as Cycle 06's polls journal as `poll once`; the store keeps each run's request IDs (K-6), and the request's digest tells the factory's from a person's.

## Required Contract

K-1. **The test seam for publication.** Compiled only under `cfg(test)`, and off unless a test turns it on for its own thread with a guard that turns it off when dropped. While it is on for a publication remote URL, every connection Manyhands opens to that URL (a fetch, an advertisement, a push, a push's verification and a push target's download) opens a local bare repository the test names instead, the checks only an SSH connection can satisfy (the URL of the connection, an observed host, one key submission, and recording the host's trust) are answered for it, and every other check runs as over SSH. While any redirect is on, a connection to a URL that is not redirected fails the test rather than reaching a network. The repository's configured remote stays an SSH URL with a user name, and its key stays selected. The SSH-harness targets that compile the library with `cfg(test)` never turn it on.

K-2. **The factory's synchronization.** A library call, for the dispatcher only, that synchronizes one ticket's branch through the ordinary request boundary as `item sync` does, with the request's command `item sync` and its target, but never merges: when the branch and its published copy or the published primary have diverged, it answers `merge_required`, before anything of a merge is recorded or prepared. Its request's digest differs from an ordinary `item sync`'s of the same ticket, so the same request ID sent in the other mode answers `request_mismatch`; every existing request's digest is unchanged. After `merge_required` the dispatcher cancels the request (`cancel_request`) and sends the same request again, which answers `cancelled` and frees the repository's synchronization reservation. No front end can send it, and the dispatcher never resumes one with `operation resume`.

K-3. **The worker record.** A library writer, for the dispatcher only, that sets a ticket's `worker` to a worker identity (`<name> <noreply@manyhands.invalid>`) and `worker_since` to a UTC time in whole seconds (`YYYY-MM-DDTHH:MM:SSZ`), or removes both, in one checkpoint commit of the ticket's file alone. It needs the ticket's worktree clean, builds the file from the one at the branch's tip changing only those two keys (every other key keeps its value and place, new keys placed as a save places a new `queue`), and commits with the clone's own configured identity, which must be exactly `Manyhands Factory <noreply@manyhands.invalid>`. A file that already holds what is asked is left as it is. It refuses a closed ticket. Nothing else in Manyhands writes the two keys; the CLI and the metadata patch still refuse them.

K-4. **Bringing commits into a ticket's branch**, for the dispatcher only, in two calls. The first takes a ticket and an ordered list of commits (each with its merge message) and computes, writing objects only, what bringing each into the branch in turn gives: nothing when the branch already contains it, a fast-forward when the branch is its ancestor, otherwise a merge commit with the branch first and the commit second, merged as `item sync` merges a ticket's branch (libgit2's merge, which reads the repository's merge attributes, with `item sync`'s handling of a closure the primary holds), committed with the clone's own identity under K-3's rule. It answers the branch's tip and the result, or the first conflict with its commit and the first conflicting path. The second moves the branch and its clean worktree from the tip to the result, and answers that it moved, that the branch was already at the result, or that the branch was at neither, moving nothing. The dispatcher records the result in its store between the two calls.

K-5. **Adoption.** A library call, for the dispatcher only, that makes a ticket's branch at a given commit and its worktree in the clone, as a local context, and hands it to the index as opening a context does. A branch already at that commit or ahead of it, with or without its worktree, is kept and its worktree completed; a branch elsewhere is refused with nothing changed.

K-6. **The store's runs.** A new migration keeps, for each run: its step, from the closed list `holding`, `started`, `running`, `returned`, `passed`, `refused`, `integrated`, `parked`, `published`, `letting_go`, `ended`; its end, `exited` (with the harness's exit status), `failed` (with the host's reason), `interrupted` or `not_started`; its outcome, `published`, `no_change`, `refused` or `parked`; the refs it was given; its persisted pass; and every write it owes, each with its kind, its request or operation ID and its arguments, written before the write is sent and marked paid, never deleted, after an answer that finishes it. A step changes in one transaction with the ticket's state, the pass and the records that go with it. A flagged ticket's state names the run, the rule (or `exchange`), the reason and the subject; a parked ticket's names the run, the reason and the path. Readers list the runs not ended. The migration applies once to a store Cycle 06 made, and changes none of its rows.

K-7. **The exchange.** For each run the dispatcher writes `exchange/<worker>/in/pack`, a pack of every object reachable from the published primary and the ticket's published branch, and `exchange/<worker>/in/refs`, one line `<id> <ref>` for each (`refs/heads/<primary>` and `refs/heads/manyhands/ticket/<ticket>`). The worker's side writes `exchange/<worker>/out/pack` and `exchange/<worker>/out/refs`, one line `<id> <ref>` per branch of its clone. The dispatcher opens the two files without following links and without blocking, and refuses: anything that is not a regular file; a ref list over 1 MiB or 10,000 lines; a line that is not a full object ID, one space and a valid ref name under `refs/heads/`; a name listed twice; two names of which one is a folder of the other; a pack over 1 GiB; a pack whose header is not version 2 or counts over 1,000,000 objects; and a pack libgit2 refuses to index. It indexes the pack into its clone, refuses the run when a listed ref names an object the clone does not hold, and writes each listed ref under `refs/manyhands-factory/runs/<run>/`. Each refusal flags the ticket with a reason from a closed list (K-11). The folders `exchange/`, `workers/`, `exchange/<worker>/{in,out}` and `workers/<worker>/` are made with mode 0700 when a run first needs them, refusing a link or a folder whose group or others can access it, and the dispatcher empties `in` and `out` before each run. The exchange is Unix only.

K-8. **The worker host and the harness.** A worker host starts a run without blocking the dispatcher and reports its end: the harness's exit status, after the host has packed the results out, or a failure with its reason. A harness runs a filled prompt in a worktree. The worker's side, run by the host, is library code: `prepare_worker` empties `workers/<worker>/` apart from `build/` and `cache/` (RFC decision 20; Cycle 07 fills them), makes `workers/<worker>/repo` from the pack in and its refs with the primary checked out, registers it local-only (publication off) in `workers/<worker>/data` with the worker's identity (`FactoryIdentity::worker(<name>)`, Cycle 06's obligation 5) in the clone's own Git configuration, opens the ticket's worktree, and last writes `workers/<worker>/run` holding the run's ID; `pack_worker` writes the pack out of every object the clone's branches reach that the refs in do not, with their ref list, and refuses when `workers/<worker>/run` does not name the run. The dispatcher runs a worker only when it is given a host; `factory run` gives none in this release, so it still starts no worker (Cycle 07 gives one). A test host runs the worker's side in the test, and a fake harness makes scripted library calls in the worker's clone.

K-9. **Runs in the tick.** With a host, each tick, holding each repository it works on while it works on it (the dispatcher's one thread does one repository's steps at a time, polling it only where a step says so): (1) Cycle 06's stop and lock checks; (2) every library write that an unended run owes is sent again under its ID, before any poll; (3) Cycle 06's polls, sent-again polls included, and recording; (4) every unended run is carried forward from its step (K-10, K-11), in run ID order, as far as it can go; (5) Cycle 06's survey and choice, made after (4); (6) a worker that holds a ticket other than its choice lets go of it (K-11) before it takes another, so a worker holds at most one ticket; (7) a run starts for each worker whose choice is a ticket and that has no unended run (K-10); (8) Cycle 06's notices and heartbeat. A ticket with an unended run is never chosen. A run whose worker `factory.toml` no longer lists is still carried to its end and then let go. A dry run starts and carries nothing. The wait between ticks ends early when a started run reports its end.

K-10. **Before a run** (step `holding` to `running`). Poll the ticket's repository and record it, as Cycle 06's polls are (sent again under their request ID after a stop); read the ticket again from the index and start nothing if it is no longer the worker's candidate. Begin the run's row and hold the ticket for the worker, at step `holding`. When the ticket has a branch, bring into it the published ticket branch and the published primary (K-4), recording each merge commit as the dispatcher's before it is published; a conflict parks the ticket (K-11's park, with no run refs) and ends the run `not_started`. Unless the ticket's file at the branch's tip already names this worker, write the worker record (K-3), recording its commit as the dispatcher's. Check the lock and publish the branch with K-2, recording after it. Then record the published primary and ticket branch as the refs given, write the pack in, fill the agent's prompt, set step `started`, start the run on the host, set step `running`, and print `run_started`. Each call's answer has the effect K-12 gives it.

K-11. **After a run** (step `returned` to `ended`). When the host reports the run's end, set step `returned` with the end. After a failure, ask the host to pack out whatever the worker's clone holds. Read and index the exchange (K-7). Run the guard with the refs given, the refs returned as the worker listed them, the run's start and end at the clock's full precision (both kept in the store), the item IDs the index lists after the last poll with the new tickets of every other run's persisted pass not yet published, the worker's identity, and the workflow and agent definition in force when it runs; a run whose agent is paused then waits at `returned`. A refusal, of the exchange or the guard, sets step `refused`, flags the ticket and keeps the run's refs; nothing of the run is published; the ticket is let go and the operator told. A pass is persisted with step `passed`, the IDs of the comment files the run added (present at the run's tip and absent from the given ticket branch, for the ticket and each new ticket) recorded as the factory's, and the pass's new commits recorded with the status the run began at, in one transaction; a persisted pass is never checked again. Then adopt each new ticket (K-5); poll the repository and record it; bring into the ticket's branch, when the pass names it, the worker's tip, the published ticket branch and the published primary, and into each new ticket's branch the published primary (K-4), recording each merge commit as the dispatcher's; set step `integrated`; publish each branch with K-2, checking the lock before each and recording after each; delete the run's refs; set step `published` and print `published`. A conflict bringing in the ticket's branch parks it: step `parked` with the run, the reason and the path, nothing of the ticket written, its worker record left, its hold released so the worker can take other work, and the operator told; the new tickets are still brought in and published. **Letting go**, after a refusal, after publishing, and at K-9's step (6): when the ticket is closed, or flagged, or its file at the published tip matches no `take` alternative of the run's agent, or is not the worker's choice, bring the published branches in, remove the worker record (K-3), publish it, and release the hold; a closed ticket only has its hold released. A run then ends with its outcome: `published`, `no_change` when its pass named no new commit, `refused` or `parked`.

K-12. **Answers.** Each call a run makes has, for each answer, one effect, and an owed write stays owed until an answer finishes it:

| Answer | Effect |
| --- | --- |
| `ok`, `already_applied` | done; the write is paid; a synchronization or poll is recorded |
| `discovery_pending`, from K-2 | published; the same request is sent again, at most three times in the tick, until it answers `ok` or `already_applied`; then the run waits for the next tick |
| `merge_required`, from K-2 | cancelled and sent again until it answers `cancelled`, then paid; the repository is polled and recorded and the branches brought in again; at most three times in a tick, then the run waits |
| `busy`, a transport failure | owed; the run waits for the next tick |
| `recovery_required`, a dirty or mismatched worktree, a wrong identity, a branch elsewhere (K-4, K-5) | owed; the run waits; the operator is told once under `run:` |
| `unlock_required`, `unlock_failed`, `no_selected_key`, `key_unavailable`, `key_rejected`, `host_approval_required`, `host_replacement_required` | the dispatcher stops, as for Cycle 06's polls; the write stays owed |
| `ticket_closed`, `remote_branch_deleted` | paid; the ticket parks with that reason, its work at the run's refs |
| a lost lock | the dispatcher stops; the run stays at its step |

K-13. **Restart.** A dispatcher's first tick is K-9's tick, and finishes every unended run before it chooses work: a run at `holding` goes on from there; a run at `started` whose worker's `run` file does not name it ends `not_started`; a run at `started` or `running` that does was ended with the dispatcher, so the host packs out whatever its clone holds, and the run continues at `returned` with the end `interrupted`; a run at `returned` is checked; a run at `passed` or later goes on from its persisted pass without the guard; a run at `refused` or `parked` finishes its flag or park and its letting go. Every owed write is sent again under its recorded ID with its recorded arguments.

K-14. **Notices and events.** A flag, a park and a run that waits on an answer of K-12 each tell the operator once, through Cycle 06's notices, under the subjects `flag:<repository>:<ticket>:<run>`, `park:<repository>:<ticket>:<run>` and `run:<repository>:<ticket>:<run>`, with the ticket's ID, short code and title as the published index has them (never as a refused run left them), and a reason from a closed list; no path, ref name, commit ID or OS or libgit2 text reaches a notice. `factory run` prints these new events: `run_started` (worker, agent, repository, ticket, run), `run_ended` (worker, run, end, outcome), `published` (repository, ticket, run, commits: a count), `flagged` (repository, ticket, run, rule, reason), `parked` (repository, ticket, run, reason) and `let_go` (worker, repository, ticket). Nothing prints them in production until Cycle 07 gives a host.

## Acceptance And Exit Evidence

Planned; nothing has been run.

| ID | Requirement | Proof |
| --- | --- | --- |
| A1 | K-1 | `repository::transport::local_remote_tests::{a_poll_fetches_through_the_seam, item_sync_publishes_and_verifies_through_the_seam, the_seam_fails_closed}` |
| A2 | K-2 | `repository::mutation::bind::sync::tests::{the_factory_sync_never_merges, the_factory_sync_has_its_own_digest, a_cancelled_sync_frees_the_reservation}`, with the named edit E-4 of the design |
| A3 | K-3, K-5 | `repository::factory_writes_tests::{the_record_is_written_and_removed, the_record_changes_only_its_keys, the_record_refuses, adopting_a_branch_at_a_commit}` |
| A4 | K-4 | `repository::factory_writes_tests::{bringing_in_each_kind_of_step, a_conflict_writes_no_ref, applying_moves_once}` |
| A5 | K-6, K-9 | `factory::records_tests::{runs_steps_ends_and_outcomes, owed_writes_and_atomic_steps, the_runs_migration_upgrades_cycle_06s_store}` and `factory::choose_tests::a_ticket_with_an_unended_run_is_not_chosen`, with the named edits E-1 and E-2 |
| A6 | K-7 | `factory::exchange_tests::{the_pack_in_holds_the_given_refs, the_reading_refuses, missing_objects_refuse_and_refs_are_quarantined, the_folders}` |
| A7 | K-8 | `factory::worker_tests::{the_clone_is_local_only_and_commits_as_the_worker, the_pack_out_holds_only_new_objects, the_run_file_names_the_run}` |
| A8 | K-9, K-10, K-12 | `factory::run_tests::{the_tick_with_runs, before_a_run}`, tables written first, with a design checkpoint; the named edit E-3 |
| A9 | K-11, K-12, K-14 | `factory::run_tests::{after_a_run_checks, after_a_run_publishes, letting_go}`, tables written first, with a design checkpoint |
| A10 | K-13 | `factory::restart_tests::each_step_finishes_once`, one row per step and per owed write |
| A11 | Scope 8, `MH-DISPATCH-006` | `factory::end_to_end_tests::implement_refuse_and_park`: through the test seam, a worker's run publishes its commits, a comment and a new ticket and lets go; a run the guard refuses flags its ticket and publishes nothing; a run that meets a person's conflicting push parks its ticket and keeps its worker record, and with an unfinished operator's merge left in that ticket's worktree another ticket of the same repository is then taken, run and published, while the parked one is not taken again |
| A12 | Scope 11 | The amendments D-1 to D-5 |
| A13 | AGENTS.md gates | Static gates; the fast tier; every SSH-harness target once, since the seam touches `src/repository/transport/` |

## Product-Owner Decisions

Decisions 1 and 2 of 2026-12-08, answering the planning questions; decision 3 of 2026-12-08, during the first review:

1. **Two Cycles** (2026-12-08). This ticket runs workers and checks and publishes their work; Cycle 06c (vh-0z35y, `01M9BTJTH2JDEB6X5H54W11P45`), filed the same day, adds the `close` and `notify` actions, notices about tickets, the rails, `factory stop --now`, `factory clear`, `factory status --watch` and `--id`, the carried findings and the SSH case. Cycle 07 can start after this Cycle, alongside Cycle 06c. Chosen over one Cycle of about 17 tasks.
2. **Parks keep the work aside** (2026-12-08). The dispatcher does its own merges and publishes with a synchronization that never merges, so no Manyhands conflict is left in its clone; a conflict writes nothing of the ticket, keeps the worker's tip at the run's refs, and tells the operator, who merges it with Git in the ticket's worktree in the factory clone and then runs `factory clear`. Other tickets carry on. Chosen over conflicts scoped to their item in the library, for every front end, and over a park that stops its repository.
3. **The returned pack's inflated size and delta depth are Cycle 07's** (2026-12-08). Neither can be measured before indexing with what the library has (a pack's entries must be inflated to be walked, and libgit2's packbuilder names delta bases by object ID), and Cycle 05's decision 19 gave the depth to Cycle 07, which builds the sandbox the packs come from. This Cycle bounds the pack file, its object count and the ref list (K-7); no worker can return a pack before Cycle 07. Chosen over a pack scanner and a new direct dependency on `flate2` here.

## Known Limits

- **No worker in production.** `factory run` gives the dispatcher no worker host, so it starts no run until Cycle 07.
- **The returned pack's inflated size and delta depth are not bounded** until Cycle 07 (decision 3).
- **Flags and parks are cleared only by Cycle 06c's `factory clear`,** and shown only in events and the operator's notices until Cycle 06c's `factory status`.
- **The CLI still promises Cycle 06b** for `--once`, `--until-idle`, `--watch`, `--id` and `--now` until Cycle 06c delivers them (obligation 7).
- **The dispatcher's merges read the repository's merge attributes,** as `item sync` does for a person, while the approval check's merge reads none: a file with `merge=union` that both sides changed merges here and may void a later approval, which a person cures by approving again.
- **Every run's pack in holds the repository's whole history,** as RFC decision 6 and Before a run step 2 have it.
- **A person who resumes a factory synchronization by hand** in `<factory>/data` with `operation resume` continues it with merging, since the mode is in the request, not the operation's journal.
- **A stop request is seen only between ticks,** so a tick that checks and publishes a large run delays it (Cycle 06's loop; Cycle 06c's rails).
- **A parked ticket keeps its worker record** until it is cleared, as the RFC has it; a closed ticket keeps the record it had when it closed.
- **A worker record whose removal meets a conflict** stays published until the next letting go publishes it; the hold is released.
- **An agent whose `changed_since` names itself** wakes once after its own run publishes a change (Cycle 06's Known Limit).
- **Polls and synchronizations leave request records** (Cycle 06's decision 12), now also one per synchronization.

## Open Questions

None open. The owner answered three on 2026-12-08 (decisions 1 to 3). Approval of the documents, the named edits to existing tests and the execution method, and the authorization of implementation, are still to come.

**Notes for other records at approval** (the planning skill's step 9): this ticket's body is rewritten to this Cycle's scope; Cycle 08's ticket (vh-pv168) gains vh-0z35y as a dependency; Cycle 06c's ticket (vh-0z35y) gets a note with the obligations above; Cycle 07's ticket (vh-pwd36) gets a note with its obligation and decision 3; and the Wave 07 document's Cycle 06b section is split into Cycles 06b and 06c, with Cycle 08's dependencies corrected.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The ticket's scope is about 17 tasks with five library changes | decision | Decision 1 | The ticket |
| Planning research | A pending synchronization conflict blocks every poll, synchronization, close and promotion of its repository, and no verb abandons it | decision | Decision 2; Departures | design F-12, F-13 |
| Planning research | `ticket close` with a remote binds no commit IDs, so its own synchronization can take in a change pushed after the approval check | settled | Cycle 06c's scope (its ticket) | design F-14 |
| Planning research | No library function writes the worker record, brings an arbitrary commit into a ticket's branch or adopts a branch at a commit | ruling | K-3 to K-5; design R-3 to R-5 | design F-6 to F-10 |
| Planning research | The transport is SSH-only at every step, and a local remote is refused when configured | ruling | K-1; design R-1 | design F-1 to F-3 |
| Planning research | A worker's name may hold a space, which a ref name may not | ruling | Departures; K-7 | Cycle 06's decision 4 |
| Planning research | `factory run` cannot run a real worker before Cycle 07's sandbox | ruling | K-8; Known Limits | RFC "Workers" |
| Review 1 (three reviews) | 9 Blocking, 43 Important, 54 Minor in all, overlapping | mixed | Revision 2, each finding checked against the source; the rows below | `review1-{source,contract,adversarial}.md` in the planning session's scratch |
| Review 1 | Bounding the pack's inflated size and delta depth needs a pack parser and an inflater; decision 19 names only the depth | decision | Decision 3 | Cycle 05's decision 19 |
| Review 1 | The worker record could never be published once the primary moved: the never-merging synchronization refuses a branch that lacks the primary | ruling | K-10 brings the published branch and primary in first; a conflict parks | `src/repository/remote/refs.rs:272-277` |
| Review 1 | `cancel_request` only marks a request cancelled; the same request sent again answers `cancelled` and frees the reservation | ruling | K-2, K-12 | `src/repository/remote/reservation.rs:846-853`; `tests/mutation_remote.rs:584-600` |
| Review 1 | A worker that fails or dies was flagged; the RFC counts it a failed run whose commits are still checked and published | ruling | K-8, K-11; end and outcome apart (K-6) | RFC "Safety rails" and "Restart"; `MH-OPS-001` |
| Review 1 | Package caches were emptied at every run, against RFC decision 20 | ruling | K-8 keeps `build/` and `cache/` | RFC decision 20 |
| Review 1 | A run waiting after three `merge_required` answers, or for a paused agent, had no way forward; a tick could start a run from a choice made before it finished another run; a held ticket that stopped matching was never let go | ruling | K-9's tick order; K-11's letting go | `src/factory/choose.rs:185-215` |
| Review 1 | Answers other than `ok` and `merge_required` had no effect | ruling | K-12 | `src/repository/mutation/outcome.rs:359-372` |
| Review 1 | The worker record's save took its fields from an undetermined draft, and could commit an operator's edit | ruling | K-3: a clean worktree, the file at the tip, two keys | `src/repository.rs:3624-3644` |
| Review 1 | A restart could check a persisted pass again, refuse its own new tickets, re-adopt a branch that moved, or pack out another run's clone | ruling | K-6's atomic steps; K-5 by state; K-8's `run` file; K-13 | design Part H |
| Review 1 | The six new events, `MH-DISPATCH-006`'s operator path and the split's other records were not amended | ruling | D-4, D-5; Notes for other records | `docs/RFC/cli-contract.md:1104` |
| Review 1 | The CLI's texts promise Cycle 06b for flags Cycle 06c delivers | ruling | Known Limits; obligation 7 on Cycle 06c | `src/bin/manyhands-cli/catalog.rs:125-149` |
