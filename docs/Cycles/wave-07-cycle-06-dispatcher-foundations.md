---
id: 01M999J779MM7KKNHYNEGR7VHZ
title: 'Wave 07 Cycle 06: The Dispatcher''s Foundations: Setup, Store And Choosing Work'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06: The Dispatcher's Foundations: Setup, Store And Choosing Work

Ticket: vh-eqzn3 (`01M91AM8JV71BNVYGNJHXTCAPR`), branch `manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 06 design](../plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-design.md). Plan: [Cycle 06 implementation plan](../plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-implementation.md).

Status: **draft**, revision 1, 2026-12-07. Not yet independently reviewed. Nothing has been built or run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 8.

## Purpose And Authority

This is the sixth Cycle of Wave 07, and the first of two that build the dispatcher (decision 1). The dispatcher is a resident process, `manyhands-cli factory run`, that hands tickets to workers, checks and publishes their work, and closes approved tickets. This Cycle builds what that rests on, and stops short of running a worker: the factory directory and its local settings, the store and the records the approval check reads, `factory setup`, choosing work and pausing agents, and a resident `factory run` that polls, records what it sees, tells the operator about the machine's state and shows what each worker would take. Cycle 06b (vh-ydygm, `01M998ZXJGAAEKNPAT1NB1WRF9`) then runs workers, calls the guard and the approval check, publishes, parks and closes.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 05 amend it: decisions 4, 9 to 14 and 19 to 21; sections "The factory directory", "The dispatcher", "Definitions", "Safety rails, notices and operating commands", "Registry and index", "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4, approved 2026-12-07: `MH-AGENT-002` (definitions run only at an approved version), `MH-AGENT-003` (hubs and conflicts), `MH-AGENT-004` (local settings), `MH-DISPATCH-001` (handing out work), `MH-DISPATCH-004` (the dispatcher's identity and data), `MH-DISPATCH-005` (notices to the operator), `MH-OPS-001` (set up, start, stop and watch), `MH-OPS-003` (one dispatcher, the poll interval, `--dry-run`), `MH-TRUST-001` (the key, unlocked once), `MH-TRUST-003` (Linux only); its decisions 2 and 3.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on, and the obligations they leave it: Wave 07 Cycle 05 (vh-j4qek, document `01M967SK60272SECG4R0XMZ0Y1`, "Explicit Exclusions And Downstream Obligations", obligations 1, 4, 8, 10 and 11, and the part of obligation 2 that is about the clock's precision); Cycle 04 (vh-r0fxr, document `01M945PFB20KABZHQ30V1YM6B1`: running agents, the store's other tables, the obligations found in its execution, and decisions 1, 9, 13, 15 and 20); Cycle 03 (vh-fz92n: local-only registrations, which this Cycle does not use and Cycle 06b's workers do); Cycle 01 (vh-9h0d1: the ticket fields and their problems).
6. The [CLI contract](../RFC/cli-contract.md), the [runtime RFC](../RFC/application-runtime-and-polling.md), the [authentication RFC](../RFC/authentication-and-credential-handling.md) and the [Git workflow RFC](../RFC/git-workflow-and-conflict-recovery.md), which this Cycle amends (design D-1 to D-5).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03, 04 and 05 |
| Ticket branch holds current main | Yes: `origin/main` `42fd4ff0` merged into the branch as `56a9e0e9` on 2026-12-07 (merged, not rebased; pushed). Task 0 merges main again |
| Dependencies | vh-fz92n (Cycle 03), vh-r0fxr (Cycle 04) and vh-j4qek (Cycle 05), all closed and merged; Cycle 05 at `636be147` on 2026-12-07, its documents promoted. vh-eqzn3 is ready |
| Shared files | Cycle 04's `src/factory/store.rs`, `src/bin/manyhands-cli/{catalog,dispatch,factory,approve}.rs` and `tests/cli/factory.rs`; Cycle 05's `src/factory/{guard,approval,history,identity,paths}.rs`. No other open ticket edits them |
| Dependents | Cycle 06b (vh-ydygm) runs workers on this Cycle's store, choice and loop; Cycles 07 (vh-pwd36) and 08 (vh-pv168) depend on Cycle 06b |
| Overlapping open tickets | vh-0jn8r, vh-bctbr and vh-yh1jn (Cycle 05's follow-ups) edit the guard and the comment readers, not this Cycle's files |
| Deployments | none: no factory directory exists on any machine that this Cycle's code must read, apart from one a person made for `factory approve` (Cycle 04's Known Limits), whose store this Cycle migrates in place |

## Scope

1. **The factory directory and `factory.toml`** (K-1, K-2): created by `factory setup`; the local settings this Cycle reads (the operator, the notice command, the poll interval, the repositories, and each agent's workers by name, decision 4), with every other key refused.
2. **The store** (K-3, K-4): new named migrations on Cycle 04's store for repositories, the commits seen from the remote in the order first seen, ticket events, the commits the factory published and the status their run began at, runs, ticket state, stop requests, notices and the running dispatcher; and the records the approval check reads (`FactoryRecords`, Cycle 05's obligation 1).
3. **`factory setup`** (K-5, K-6): adopts the operator's `git clone` of each repository (decision 2), registers it in the factory's own data directory, sets the dispatcher's identity, approves the host after showing its fingerprint, imports and selects the key, asks the operator to confirm the CI rule (decision 3, Cycle 05's obligation 11), and records every commit already published as seen.
4. **Choosing work** (K-7, K-8): each agent's `take` evaluated across the repositories it serves, the two factory conditions from the store, the dispatcher's exclusions, and one order across repositories.
5. **Pausing agents** (K-9): for governance, waiting approvals, invalid definitions and definitions holding Unicode format characters, and skipping repositories in pull-request mode, without a CI confirmation, or not set up; with a notice to the operator.
6. **`factory run`** (K-10 to K-13): the resident process, its lock, its key, its timer, its polls and records, its events, its notices, `--dry-run`, and `factory stop` and `factory status`, Linux only.
7. **A test seam for publication** (K-14): in test builds only, the transport fetches from and pushes to a local bare repository, so that library tests poll, synchronize and close without SSH.
8. **Amendments** to the RFC, the CLI contract, the runtime, authentication and Git workflow RFCs (design D-1 to D-5).
9. **Tests**: library unit tests first, CLI integration tests without SSH, and one SSH case (decision 7).

## Explicit Exclusions And Downstream Obligations

**Running a worker** is Cycle 06b's (vh-ydygm): the worker record, the exchange, the harness interface and the fake harness, the rails, calling the guard and the approval check, publishing, parks, the `close` and `notify` actions, notices about tickets, restart recovery of runs, `factory run --once` and `--until-idle`, `factory stop --now` ending runs, `factory clear`, and `factory status --watch` and `--id` (decision 6). Nothing in this Cycle writes a run, a published commit, a held, flagged, parked or stuck ticket, or a worker record: this Cycle creates those tables and reads them, and Cycle 06b writes them.

**The sandbox, harness profiles, `factory check`, `factory login` and `factory follow`** are Cycle 07's (vh-pwd36), with the `factory.toml` keys they read.

**This Cycle's obligations on Cycle 06b**, carried to its planning:

1. **Records.** Write a run's rows, and the commits a passed run published with the status the run began at, through the store functions of K-3 (`record_published`), so that `FactoryRecords` (K-4) answers from them. Record what the dispatcher's own publication changes on a ticket's published branch with the run that made it (K-3's ticket events), so that `person_commented_since` and `changed_since` (K-8) can leave a run's own changes out.
2. **Comments the factory published.** Record the IDs of the comments each passed run adds (the comment files at T and not at S), so that K-8 never counts them as a person's.
3. **Fetches outside `poll once`.** Every fetch the dispatcher makes (an `item sync`, a close's synchronization) is followed by K-3's recording before either check runs (Cycle 05's obligation 1), holding the repository's lock.
4. **Held tickets.** Write `ticket_state.worker` when a worker takes a ticket and clear it when it lets go, so that K-7's first choice (a worker's in-progress ticket) and its exclusions hold.
5. **The worker's identity** is `FactoryIdentity::worker(<name>)` for a name K-2 accepted.

**Cycle 05's obligations 2, 3, 5, 6, 7, 9 and 12** fall on Cycle 06b. This Cycle meets obligation 1's recording of commits seen (K-3) and its `FactoryRecords` (K-4), obligation 4's clone rules for the clones it adopts (K-6), obligation 8 (K-8 is the only reader of the first-seen order), obligation 10 (K-2 refuses a worker named `Manyhands Factory`; nothing in this Cycle commits) and obligation 11 (K-6, decision 3).

**Cycle 04's obligations on this Cycle** (its Cycle document, "Obligations found in execution"): each clone's URL is checked against `factory.toml` (K-6); `take` is evaluated (K-7), through the public ticket list rather than a public form of `TicketFilter::matches` (Departures); `approved_coverage` is passed to `governance` (K-9); definitions holding Unicode format characters do not run (K-9, Cycle 04's decision 20); and agents cannot approve definitions by writing them, since no worker runs in this Cycle; that stays an obligation on Cycle 07, whose sandbox must neither mount the factory directory nor set `MANYHANDS_FACTORY_DIR`, so that a worker's `agent` or `queue` write finds no store to approve in.

## Departures From The RFC And The Ticket

- **Setup adopts the operator's clones** (decision 2). The RFC has `factory setup` clone each repository; Manyhands has no clone operation and never runs `git`, so setup prints the `git clone` command for a clone that is missing and adopts one that is there (K-5, K-6).
- **Workers are named in `factory.toml`** (decision 4). The RFC's `factory.toml` gives each agent a number of workers and "the worker and dispatcher names"; it now lists each agent's workers by name, and names no dispatcher, whose identity Cycle 05's decision 13 fixed as `Manyhands Factory <noreply@manyhands.invalid>` (K-2).
- **`factory.toml` holds this Cycle's keys only.** The RFC lists the skill and plugin sources, the sandbox's extra paths, the timeout, the maximum runs and the backoff; Cycles 06b and 07 add those keys with the code that reads them, and until then each is an unknown key and refused (K-2).
- **`factory clear`, `factory status --watch` and `factory status --id`** are Cycle 06b's (decision 6), and so is the RFC's test seam for publication (decision 9). This Cycle's tests poll through the existing `synthetic_fetch` seam, the RFC's "poll's test seam".
- **`factory run` starts no worker** in this Cycle; `--once` and `--until-idle` answer `command_unavailable` until Cycle 06b (K-10).
- **`take` is evaluated through the public ticket list** (K-7), `list_tickets_ordered` with one alternative's filter, rather than through a public form of `TicketFilter::matches`, which Cycle 04's obligations named. The answer is the same: the list applies that filter to every ticket of the index.
- **The journal's command.** The RFC says each operation the dispatcher runs carries "attribution (`command` `factory`)". The dispatcher's polls run through the ordinary mutation boundary, whose journal records the request's command, `poll once`; the dispatcher's own store and events say which polls were the factory's (K-10). Recording `factory` would change the request record for every front end, and nothing reads it.
- **The key check at start** is the dispatcher's first authenticated poll (K-10): an imported key's passphrase is checked only when it signs, so "a key it cannot use stops it before any work" holds at the first connection, before any choice is made.

## Required Contract

K-1. **The factory directory.** It is `MANYHANDS_FACTORY_DIR`, or `<data_local_dir>/manyhands-factory` (Cycle 04). `factory setup` creates it with mode 0700, and creates `data/`, `clones/` and `logs/` in it with mode 0700; the other folders of the RFC's layout are Cycles 06b's and 07's. A path that exists and is not a directory, or a symbolic link, is refused (`invalid_path`). An existing directory keeps its mode, and setup reports a mode that gives the group or others any access. The dispatcher's Manyhands data directory is `<factory>/data`, used through `RepositoryService::open_at`, as Cycle 04's `factory approve` uses it.

K-2. **`factory.toml`.** A regular file of at most 64 KiB, UTF-8 TOML, read without following a link. Its keys:

| Key | Value | Default |
| --- | --- | --- |
| `operator` | an identity, `Name <address>`, valid as a ticket's `assignee` is (`canonical::is_valid_identity`), not at `manyhands.invalid` | required |
| `notify` | a non-empty array of strings, the first not empty: the notice command's argument list | none: notices go to the event stream |
| `poll_interval_seconds` | an integer from 60 to 86,400 | 300 (decision 8) |
| `[[repository]]` | one table per repository, at least one: `name` (matching `^[a-z][a-z0-9-]{0,63}$`, also the clone's folder) and `url` (an SSH URL that `RepositoryUrl::parse` accepts) | required |
| `[agents.<agent>]` | one table per agent that runs here, the agent's name matching an agent file's name rule (`^[a-z][a-z0-9-]{0,63}$`): `workers`, a non-empty array of worker names | none: no agent runs |

Worker names (decision 4) start with an ASCII letter, hold only ASCII letters, digits, spaces, `.`, `-` and `_`, are at most 64 bytes, do not end with a space, and are never `Manyhands Factory`. Two repositories may not share a name or a URL (compared as `RepositoryUrl`), and no two workers share a name, compared ignoring ASCII case, across all agents. Any other key, at any level, is a problem. Every problem is reported, each with the key it concerns and a code from a closed list, and any problem makes the file invalid: `factory setup`, `factory run` and `factory status` then answer `invalid_configuration` with the problems in `data`, and run nothing. An agent named here that no repository's definitions hold serves nothing, which is not a problem.

K-3. **The store's records.** One named migration, `dispatcher`, adds the tables of design Part B to Cycle 04's store, after `definition_approvals`; a store opened without migrating reads them as empty. One counter gives every recorded commit and ticket event its place in the order first seen; it only grows. Records are keyed by the repository's URL as `RepositoryUrl` gives it (its source, as Cycle 04's approvals are keyed).

- **Commits seen** (Cycle 05's obligation 1). After setup's adoption of a clone and after every fetch the dispatcher makes, before anything reads its records, every commit reachable from a ref under `refs/remotes/<publication remote>/` and not yet recorded is recorded as seen, with its place in the order; the tip of each such ref is recorded as its last seen tip. A commit is recorded once, at its first sighting.
- **Ticket events.** When the last seen tip of `refs/remotes/<publication remote>/manyhands/ticket/<ID>` moves from O to N (O being the previous tip, or, for a branch seen for the first time, the merge base of N and the published primary, or no commit when there is none), the dispatcher records a comment event for each comment ID present under `.manyhands/comments/<ID>/` at N and absent at O that the store does not hold as published by the factory, and one change event when O's and N's trees differ at any path other than that comment folder and other than the front matter of the ticket's `ticket.md`. Comment events are read from the comment files' names, never from a comment's `created_by` or from the commits between O and N (Cycle 05's obligation 12).
- **Published commits and comments**, **runs** and **ticket state** have their tables and their writing functions in this Cycle; Cycle 06b calls the writers. A commit recorded as published keeps the first status its run began at; a second, different status for it marks it as having none (write-once).

K-4. **`FactoryRecords`.** The store answers Cycle 05's interface for one repository from a snapshot read in one transaction before a check: `seen_from_remote` is true exactly for a commit recorded as seen; `published_by_factory` exactly for a commit recorded as published; `run_began_at` is the status recorded for it, or none when there is none or two differed. A store that cannot be read answers an error before any check runs, never a guess.

K-5. **`factory setup`**, Linux only (K-15), at the operator's terminal, and safe to run again:
1. It creates the factory directory (K-1). Without a `factory.toml` it writes a commented template with mode 0600 and stops; with an invalid one it stops (K-2).
2. With `--key <path>`, it imports the key in `<factory>/data` as an imported key and selects it; an already imported key is selected again. Without `--key`, it uses the key selected there, and with none it stops with `no_selected_key` before any repository step that connects.
3. For each repository in `factory.toml`, in order: when `clones/<name>/` is absent, it reports the command `git clone <url> <factory>/clones/<name>` and goes on to the next repository; otherwise it adopts the clone (K-6). A repository it has already finished is checked again and changes nothing.
4. Its answer lists each repository's state (`ready`, `clone_missing`, `refused` with a code and reason, `waiting` for the host's or the CI rule's consent) and is `ok` only when every repository is ready; otherwise it is blocked with the first not-ready repository's code (`path_not_found` for a missing clone, the refusal's code, `host_approval_required`, `confirmation_required`).

K-6. **Adopting a clone**, in this order, each step done once and skipped when already done:
1. The clone's checks: a Git working directory, not bare and not a linked worktree; Cycle 05's repository checks (no `info/grafts`, non-empty `shallow`, `refs/replace/` ref, `objects/info/alternates` or commit-graph file); the working tree's `.manyhands/config.toml` valid, naming a publication remote whose Git URL is the URL `factory.toml` gives (as `RepositoryUrl`); its primary branch checked out and clean. A failure refuses the repository with `invalid_path` and the reason, or `invalid_configuration`, `wrong_branch` or `worktree_not_clean` as Manyhands' registration answers them, and writes nothing.
2. The clone's local Git configuration: `user.name` `Manyhands Factory` and `user.email` `noreply@manyhands.invalid` (Cycle 05's obligation 10), and `gc.auto` 0, `maintenance.auto` false, `gc.writeCommitGraph` false and `fetch.writeCommitGraph` false, so that a person's `git` command in the clone neither collects it nor writes a commit-graph file (obligation 4).
3. Registration in `<factory>/data` with publication on (`RepositoryService::enable`).
4. The host: the dispatcher observes the publication remote's host with the selected key and, unless it is already pinned to the same key, shows the host, port, algorithm and fingerprint and asks the operator to approve; approval pins it in `<factory>/data` (the ordinary `host approve`). A refusal or no terminal leaves the repository waiting, and nothing is pinned.
5. The CI rule (decision 3, Cycle 05's obligation 11): setup shows the rule for the repository (its remote must run no CI with the repository's secrets or a write token on `manyhands/ticket/*` branches) and asks the operator to confirm it; the store records the confirmation with its time and the operator's identity. A refusal or no terminal leaves the repository waiting.
6. The baseline: every commit published at that moment is recorded as seen (K-3), and the store records the repository as set up, with the order's place at that moment as its baseline.

K-7. **Choosing work.** For each worker, in `factory.toml`'s order, among the repositories its agent serves and is not paused for (K-9): first the ticket the worker holds (`ticket_state.worker`), when it still matches; otherwise the first ticket, across those repositories, that matches any of the agent's `take` alternatives and is not excluded, in one order: a ticket with a priority before one without, the smaller first, then by ID, which is creation order. A ticket matches an alternative when it is in that alternative's `list_tickets_ordered` answer (its filter: closure open, readiness ready) and the alternative's factory conditions hold (K-8). Excluded, whatever `take` says: a ticket that is closing, has no queue, has one of the problems `invalid_queue`, `invalid_priority`, `invalid_assignee` or `invalid_worker`, is flagged, parked or stuck, is held by another worker, or that another worker chose earlier in the same pass. No ticket is chosen for two workers. A worker with nothing to take is idle, with the reason (no repository served, paused everywhere, nothing matches).

K-8. **The factory conditions.** "Since this agent's last run on the ticket" means: ticket events recorded after the place in the order at which that agent's latest run on the ticket began, other than the events that run's own publication recorded; and, when the agent never ran on it, ticket events recorded after the repository's baseline (K-6, step 6). `person_commented_since: true` holds when a comment event lies in that range; `changed_since: <agent>` holds when a change event lies in the range defined by `<agent>`'s runs. The approval check never reads the order (Cycle 05's obligation 8).

K-9. **Pausing and skipping.** A repository is skipped, and no agent takes its tickets, while it is not set up (K-6), its CI rule is not confirmed, its registration is in pull-request mode, or the last poll answered that a conflict waits in it. An agent is paused for a repository it would serve when, with governance read over the published definitions with the store's approved coverage (`governance(&sets, Some(&approved_coverage(store)))`, Cycle 04's decisions 9, 13 and 15): the repository is in conflict or unreadable, or governance is incomplete; the governing source is in pull-request mode, so it keeps its approved coverage and its repositories wait (Cycle 04's decision 15); the governing set's workflow is invalid or waits for approval, or holds a Unicode format character; or the agent's own file is invalid, waits for approval, or holds a Unicode format character (Cycle 04's decision 20). A repository governed by no source is served by no agent. Each skip and pause has a reason from a closed list, shown by `factory status` and in the events.

K-10. **`factory run`**, Linux only:
1. It reads `factory.toml` (K-2), takes the lock (K-11) and opens the store and `<factory>/data`; a dispatcher already running answers `factory_running`. These failures answer with the ordinary envelope, before any event.
2. It runs ticks until it stops. A tick: takes the stop requests made after the dispatcher started; polls each repository whose interval has passed since its last poll, through the ordinary `poll once` in `<factory>/data` with the dispatcher's key session; records what each poll fetched (K-3); then works out the skips, pauses and choices (K-7, K-9) and emits an event for each that changed since the last tick, and the operator's notices for them (K-12).
3. The first poll that authenticates is the key check: an answer of `no_selected_key`, `key_unavailable`, `unlock_required`, `unlock_failed` or `key_rejected` then, or at any later poll, stops the dispatcher with that code, after a notice to the operator. A passphrase is asked for once, at the terminal the dispatcher was started from, and kept for the process; with an SSH agent that holds the key, nothing is asked. Other poll failures are events, and the repository is polled again at its next interval.
4. It starts no worker. `--once` and `--until-idle` answer `command_unavailable` ("arrives with Cycle 06b") and do nothing.
5. `--dry-run` runs one tick that polls every repository, prints its events and its choices, and stops.
6. It stops at a stop request, at the first Ctrl-C, or on a key failure, after the tick in progress; it writes `stopped` and releases the lock. A second Ctrl-C ends it at once.
7. All times come from the dispatcher's clock, and its waits from an injected sleeper, so that tests drive ticks without waiting.

K-11. **The lock.** `/tmp/manyhands-factory.lock`, opened read-only without following a link (created read-only for everyone when absent), must be a regular file, and is held with an exclusive, non-blocking `flock` for the dispatcher's life; the operating system releases it when the process ends. A lock another process holds answers `factory_running`.

K-12. **Notices to the operator.** The operator is told when a repository starts being skipped or an agent starts being paused, with the reason; when the reason changes; and when the dispatcher stops on a failure. One notice is sent for each such change, not each tick: the store keeps the last reason told for each subject. With `notify` set, the command runs once per notice, never through a shell, with the dispatcher's environment plus `MANYHANDS_NOTICE_REPO`, `MANYHANDS_NOTICE_TICKET`, `MANYHANDS_NOTICE_SLUG`, `MANYHANDS_NOTICE_TITLE`, `MANYHANDS_NOTICE_REASON`, `MANYHANDS_NOTICE_DETAIL` and `MANYHANDS_NOTICE_RECIPIENT` (empty when a notice has none, as a machine notice has no ticket), and the same values as one JSON object on standard input. Each value has control characters and Unicode format characters removed and is cut to at most 1,024 bytes on a character boundary. A command that has not ended after 30 s is killed. Its output is discarded, and its failure is an event that never stops the dispatcher. Without `notify`, the notice is an event only.

K-13. **Events, `factory stop` and `factory status`.**
- `factory run` prints one line per event, or with `--json` one JSON object per line, each with its kind and time; the kinds and their fields are design Part G's. Values in human lines have control and format characters escaped.
- `factory stop [--now]` records a stop request when a dispatcher is running, and answers `already_applied` with nothing written when none is. In this Cycle `--now` is the same as `stop`; Cycle 06b gives it its own meaning.
- `factory status` reads `factory.toml`, the store and `<factory>/data` without the lock and without polling: whether a dispatcher is running, each repository's state, last poll and skip reason, each worker's agent and what it would take now, and each paused agent and its reason. With no factory directory it answers `ok` with nothing set up.

K-14. **Result codes.** Two codes join the registry, appended after `pull_request_mode` in every ordered list: `platform_unsupported` (blocked, exit 3: "The factory runs only on Linux in this release.") and `factory_running` (blocked, exit 3: "A factory dispatcher is already running on this machine."). Every other answer reuses an existing code.

K-15. **Platforms** (`MH-TRUST-003`). `factory setup` and `factory run` answer `platform_unsupported` off Linux and do nothing; `factory stop` and `factory status` work on every platform. Everything compiles and its tests pass on the native targets.

K-16. **No change for anyone else.** No existing command changes its answer, apart from the help and inventory listing the new verbs; nothing reads `MANYHANDS_FACTORY_DIR` but the CLI; a repository without a factory directory on the machine sees nothing new.

## Acceptance And Exit Evidence

| ID | Requirement | Proof (planned; nothing run yet) |
| --- | --- | --- |
| A1 | K-2 | `factory::config_tests::{the_settings_parse, every_problem_is_reported, worker_names, reading_the_file}` (Task 1) |
| A2 | K-3, K-4 | `factory::records_tests::{the_migration_upgrades_cycle_04s_store, the_order_only_grows, factory_records_answer_from_the_store, a_began_status_is_written_once}` (Task 2) |
| A3 | K-3's commits seen and ticket events | `factory::observe_tests::{a_fetch_records_each_commit_once, comment_and_change_events}` (Task 3) |
| A4 | K-7, K-8, K-9 | `factory::choose_tests::{the_order_across_repositories, the_exclusions, a_held_ticket_comes_first, the_factory_conditions}`, `factory::choose_tests::candidates_from_the_index`, `factory::pause_tests::skips_and_pauses` (Task 4) |
| A5 | K-11, K-12 | `factory::lock_tests::{one_holder_at_a_time, a_link_or_other_file_is_refused}`, `factory::notice_tests::{values_are_cleaned_and_cut, the_command_gets_the_environment_and_standard_input, a_slow_command_is_killed}` (Task 5) |
| A6 | K-1, K-5, K-6 | `factory::setup_tests::{the_directory_and_template, a_missing_clone_is_reported, the_clone_checks, adoption_registers_and_records, consents_wait_without_a_terminal}` (Task 6) |
| A7 | K-10, K-13 (stop) | `factory::dispatcher_tests::{a_tick_polls_records_and_chooses, the_interval_and_the_stop_request, a_key_failure_stops_the_dispatcher, events_change_only_when_state_changes}`, through the poll's `synthetic_fetch` seam with an injected clock (Task 7) |
| A8 | K-10 to K-15 at the CLI | `tests/cli/factory.rs` rows for `factory setup`, `run`, `stop` and `status` without SSH (Tasks 8 and 9), the help and inventory goldens, the result-code tables, and a test of `platform_unsupported` that runs on the native targets other than Linux |
| A9 | Decision 7 | One SSH case in `remote_polling`: `factory_setup_approves_the_host_and_the_first_poll_records`, setup over the SSH harness with scripted consents, then one tick that polls and records (Task 10). Why SSH: the host's approval and the factory's key signing in exist only over SSH, and `synthetic_fetch` skips both |
| A10 | Scope item 8 | The amendments D-1 to D-5 (Task 10) |
| A11 | AGENTS.md gates | Static gates; the fast tier; the SSH tier's `remote_polling`, which gains the case, and `cli_remote`, which compiles the CLI's catalog and so meets AGENTS.md's "when unsure, run it" (Task 11). Native CI after merge, with the owner's dispatch only |

## Product-Owner Decisions

Decisions 1 to 9 of 2026-12-07, answering the planning questions:

1. **Two Cycles** (2026-12-07). This ticket builds the dispatcher's foundations; Cycle 06b (vh-ydygm, `01M998ZXJGAAEKNPAT1NB1WRF9`), filed the same day, runs workers, checks and publishes their work, parks and closes, and carries the end-to-end and SSH acceptance of the publishing and closing. Cycles 07 and 08 depend on Cycle 06b. Chosen over one Cycle of about 22 tasks, the foundations on a new ticket first, and three Cycles.
2. **The operator clones** (2026-12-07). `factory setup` prints the `git clone` command for each missing clone and adopts a clone that is there after checking it (K-6). Chosen over a library clone over Manyhands' transport, which needs new fetch code and a first-contact host check before any registration exists.
3. **The CI rule is confirmed at setup** (2026-12-07). Setup states Cycle 05's obligation 11 for each repository and asks the operator to confirm it at the terminal; the store keeps the confirmation, and the dispatcher skips a repository without one, with a notice. Chosen over a key in `factory.toml` and over documentation only.
4. **Workers have names** (2026-12-07). Each agent's entry in `factory.toml` lists its workers by name, a team rather than a count, and the operator chooses the names (a theme, or names such as `opus5.5-1`); Manyhands ships no theme. Names are unique ignoring case, never `Manyhands Factory`, at most 64 bytes, starting with a letter, and of ASCII letters, digits, spaces, `.`, `-` and `_` only, so that a name is also its folder and its `--worker` argument. The single quote is left out on the owner's word, for shell quoting. Renaming a worker gives it a new identity. Chosen over workers named `<agent>-<n>` from a count.
5. **Workers comment as themselves, and sign with their role** (2026-12-07). A worker's comments carry its own identity, as the guard requires; the agents' prompts or the factory-mode skill have a worker end each comment with a signature line naming its role, which is Cycle 08's (noted on vh-pv168).
6. **`factory clear`, `factory status --watch` and `--id` move to Cycle 06b** (2026-12-07), where tickets are first flagged, parked and made stuck and quarantine refs exist.
7. **One SSH case in this Cycle** (2026-12-07): setup approves the host from its fingerprint, and the dispatcher's first poll over SSH records what it saw (A9). Chosen over none here.
8. **Poll interval: 300 seconds by default** (2026-12-07), in `factory.toml`, against the script's 900.
9. **The test seam for publication moves to Cycle 06b** (2026-12-07). The transport insists on an observed host, one key submission and the remote's SSH URL before and after every step, and a push opens a second connection, so a seam that fetches from and pushes to a local repository needs test-only branches in about six places in the transport. This Cycle publishes nothing, and its tests poll through `synthetic_fetch`. Chosen over building the seam here.

## Known Limits

- **Another account can hold the lock.** `/tmp/manyhands-factory.lock` is shared by every account on the machine, as the RFC wants one dispatcher per machine, so a local account that holds it keeps the dispatcher from starting (`factory_running`).
- **Comments seen are comments present.** A comment added and removed between two polls is never seen, and an edited comment is not a new one, so neither wakes an agent with `person_commented_since`.
- **The baseline.** Commits and comments published before setup count as seen at the baseline: an approval already in history counts as seen, and a comment made before setup wakes no agent.
- **`factory status` recomputes.** It reads the index and the store as they are, without polling, so between polls it can show a choice the running dispatcher has not made yet, or one it made from older data.
- **The operator's own data directory.** Setup cannot see the operator's own Manyhands data directory, so it cannot stop the operator registering a factory clone there, which the RFC forbids; the documentation says so.
- **Polls leave request records.** Each poll runs through the ordinary boundary and leaves a request record in `<factory>/data`, one per repository per interval. Design U-1 checks whether they are kept for ever.
- **A conflict waiting in a repository skips it whole.** Manyhands refuses every poll of a repository while a synchronization conflict waits in it, so its tickets wait until a person resolves it. Nothing in this Cycle makes one; Cycle 06b's parked tickets meet it (vh-ydygm's ticket records the problem).

## Open Questions

None yet: the owner answered nine on 2026-12-07 (decisions 1 to 9). The documents' approval, the named test edits, the execution method and the authorization of implementation are asked for when the documents are presented.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The ticket's scope is about twice Cycle 05's | decision | Decision 1 | The ticket; the Wave document |
| Planning research | Manyhands has no clone operation and never runs `git` | decision | Decision 2 | RFC "The factory directory"; `src/repository/transport/` has no clone |
| Planning research | Cycle 05's obligation 11 has no mechanism | decision | Decision 3 | Cycle 05's Cycle document, obligation 11 |
| Planning research | The RFC gives a count of workers and a dispatcher name; Cycle 05 fixed the dispatcher's identity | decision | Decision 4; Departures | RFC "The factory directory"; Cycle 05's decision 13 |
| Planning research | `clear` and `status --id` have nothing to act on before Cycle 06b | decision | Decision 6 | Design Part G |
| Planning research | Setup's host approval and key are reachable only over SSH | decision | Decision 7 | Design F-11 |
| Planning research | A local transport for tests fails the transport's host, key and URL checks | decision | Decision 9 | Design F-12 |
| Planning research | A waiting synchronization conflict blocks every poll of its repository | settled | Known Limits; carried to Cycle 06b's ticket | Design F-13 |
| Planning research | The close's own synchronization can merge after the approval check; no merge of an arbitrary commit; the journal's command | settled | Carried to Cycle 06b's ticket | vh-ydygm's body |
| Planning research | The journal records the request's command, not `factory` | ruling | Departures; design R-9 | Design F-14 |
