---
id: 01M91G3HP4PRB8HNGCWMNCZ2T2
title: 'Wave 07 Cycle 03: Local-Only Registrations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 03: Local-Only Registrations

Ticket: vh-fz92n (`01M91AM0JEM7MB1FCV6CQ8P1WB`), branch `manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 03 design](../plans/2026-12-04-wave-07-cycle-03-local-only-registrations-design.md). Plan: [Cycle 03 implementation plan](../plans/2026-12-04-wave-07-cycle-03-local-only-registrations-implementation.md).

Status: **draft**, revision 1, not yet independently reviewed. Nothing has been implemented or run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 6.

## Purpose And Authority

This is the third Cycle of Wave 07. A registration can have publication off. `repo enable --local-only` registers a clone without a usable publication remote, key or host trust, also when its committed configuration names a remote the clone lacks. In such a registration every write is local and leaves nothing pending: saves and comments are recorded and stop there. Every verb that would reach the publication remote or reserve the repository's remote row answers a new code, `publication_off`, before it writes anything, and so do close and promote. A new verb, `context materialize`, creates an item's worktree from a branch the clone already has, without a poll. `repo inspect` and `repo list` show the setting. The factory's workers use all of it from Cycle 06 on: a worker's clone, rebuilt from a pack in the sandbox for every run, is registered local-only and its ticket's worktree is materialized, so an agent's saves and comments stay in the sandbox until the dispatcher checks and publishes them.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`: decision 5; sections "Today" (Publication), "Approaches considered" (B and D), "The dispatcher" (Before a run, step 3), "Workers" (Agents' writes), "Registry and index", "Testing" and "Left to planning" (the first item).
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.2, approved 2026-12-04: `MH-DISPATCH-002` (agents cannot publish; their saves and comments are recorded locally) and `MH-TRUST-001`.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The [CLI contract](../RFC/cli-contract.md), the [Git workflow RFC](../RFC/git-workflow-and-conflict-recovery.md) and the [index RFC](../RFC/repository-index-persistence-and-refresh.md), each amended by this Cycle (design D-1 to D-3).
6. The [MVP RFC](../RFC/mvp-rfc.md)'s "local-only" repository, one with no publication remote whose publication is reported pending, which this Cycle leaves as it is and tells apart from publication off (design R-1).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04 |
| Ticket branch holds current main | `origin/main` `cb3721d7` merged at `ef83bebd` (merged, not rebased; pushed) |
| Dependencies | none |
| Running beside it | vh-9h0d1 (Cycle 01), in another session. Shared files: the end of `migrate_registry` (`src/repository/discovery.rs`), where Cycle 01's item columns and this Cycle's registry column each add a call; the CLI contract; `src/repository/mutation/command.rs` if Cycle 01 adds a command. Whichever merges second resolves the text; neither changes the other's contract. |
| Dependents | vh-eqzn3 (Cycle 06, the dispatcher) and vh-pwd36 (Cycle 07, workers) use the setting and `context materialize` |
| Overlapping open tickets | vh-0tcrp (registration without a remote or key: this Cycle delivers the part the factory needs, and the ticket is updated at closure with what is left); `01M4JXSRK386P4KBKFX5VV5C4K` (split the local database so settings survive index failures: until then the setting is lost with a replaced registry, K-1); vh-hrbr4 (the poll's `complete` materialization record left after a close: `context materialize` refuses only an unfinished record, design Part D); `01M5E7EPQ11P487GBG2Q9MTVF6` (registering without a Git identity: not needed here, since a worker sets its identity in its clone's Git configuration) |
| Deployments | none: no registration has publication off before this Cycle |

## Scope

1. **The setting and the flag** (design Part A): the registry's `repositories.publication`, `on` or `off`, default `on`, never committed; `repo enable --local-only` sets it, without the publication remote's eligibility check that refuses a clone today.
2. **The publication gate** (Part B): a total table of the boundary's commands, beside the setup gate, that refuses with `publication_off` every command that would reach the publication remote or reserve the remote row, close and promote among them, before any registry write; the library's poll refuses the same way, and the automatic poll's eligibility says no, so the desktop never polls such a registration.
3. **Local comments** (Part C): `comment add` records its checkpoint and stops, with nothing pending.
4. **`context materialize`** (Part D): a new verb that creates an item's worktree from its existing local branch.
5. **Reads** (Part E): `repo inspect` and `repo list` show the setting.
6. The amendments to the CLI contract, the Git workflow RFC, the index RFC, the API audit and the skills (design D-1 to D-6).

## Explicit Exclusions And Downstream Obligations

- **The factory's use of it** is Cycle 06's (vh-eqzn3) and Cycle 07's (vh-pwd36): the pack, the clone made from it inside the sandbox, which refs that clone holds, and the commands the sandbox runs.
- **Changing the setting in place** (decision 2), **the desktop showing or choosing it** (decision 4), **materializing from a remote-tracking ref** (decision 1) and **other transports** stay with vh-0tcrp.
- **A publishing registration without a publication remote** is unchanged: its comments still report publication pending (`no_publication_remote`) and its close and promote still integrate locally (K-5).
- **No change to the transport, the key verbs, the host-trust model or any remote operation's own code.** The gate stops commands before they reach them.
- **No SSH case.** Nothing here reaches the transport, so the SSH-harness targets run only as AGENTS.md's table selects them, once at review-ready.

**Notes to leave on other tickets at approval** (the planning skill's step 9): vh-eqzn3 and vh-pwd36, the verb names and answers they build on (`repo enable --local-only`, `context materialize`, `publication_off`), and that `context materialize` takes a local branch only, so the worker's clone must hold `manyhands/ticket/<ID>` as a local branch; vh-0tcrp, what this Cycle delivered and what is left of it.

## Departures From The RFC And The Ticket

- The RFC's decision 5 names "synchronizations and polls" and close and promote. The gate also refuses the other commands that reach the publication remote or reserve the remote row (the host verbs with `--repo`, `context retire`, `context cleanup`, `ticket withdraw-closure`, `item resolve-history`, and `operation resume` of a remote operation), and `remote select`, whose only use is to publish (decision 5).
- The ticket's "the library shape for materializing a ticket's worktree": a CLI verb as well, for documents as well as tickets, in any registration (decision 1).
- The RFC's "close and promote refuse": with `publication_off`, before the lifecycle observes anything (decision 3).

## Required Contract

1. **(owner's eye)** `repo enable --local-only` registers the repository with publication off. It needs no publication remote, key, host trust or network, and registers a clone whose configuration names no remote, a remote the clone lacks, or a remote whose URL is not SSH. On a repository with no configuration it writes the "Initialize Manyhands" commit as a direct enable does. With `integration: pull_request`, on a repository it would set up, it answers `invalid_input`; a clone already configured for pull requests registers. Without the flag, `repo enable` is unchanged, and a request recorded before this Cycle replays as it did.
2. **(owner's eye)** On a root already registered, `repo enable` with the other setting answers `invalid_input` and writes nothing; with the same setting it answers `already_applied`. The setting changes only by `repo remove` and `repo enable` again (decision 2).
3. The setting lives in the registry and is never committed. Every registration made before this Cycle reads `on`.
4. **(owner's eye)** In a registration with publication off, these commands answer `publication_off` (blocked, exit 3, recovery `none`) and leave the remote tables, the operation journals and the lifecycle records as they were: `item sync`, `repo sync`, `poll once`, `item republish`, `item resolve-history`, `conflict resolve`, `host observe`, `host approve` and `host replace` with `--repo`, `context retire`, `context cleanup`, `ticket close`, `ticket withdraw-closure`, `document promote`, `remote select`, and `operation resume` of a remote operation. Every other command works as in an ordinary registration.
5. **(owner's eye)** In such a registration `ticket create`, `ticket save`, the document verbs and `comment add` work and leave nothing pending: their answers say `publication: not_requested`, `operation list` lists nothing for them, and no row is written to `remote_operation_records`.
6. **(owner's eye)** The library's poll refuses a registration with publication off before it writes anything, and the automatic poll's eligibility answers not eligible for it, so the desktop never polls it. The desktop shows nothing new (decision 4).
7. **(owner's eye)** `context materialize --repo R --id <ID>` creates `.manyhands/worktrees/<ID>` for the existing local branch `manyhands/ticket/<ID>` or `manyhands/document/<ID>`, in any registration, and answers `ok` with the new context, after which the item reads and writes as any active item does. It needs the root on its primary branch with its configuration file unchanged (design R-15), the branch checked out nowhere else, its tree conforming and holding that item, and no unfinished close, promote, cleanup or poll materialization of the item. It answers `already_applied` when that worktree is already there on that branch, `item_not_found` when no such branch exists, and otherwise refuses with nothing created (design Part D). It takes no remote-tracking ref (decision 1).
8. **(owner's eye)** `repo inspect` (for a registered root) and `repo list` give `publication`, `on` or `off`; human output says `Publication: off` and `publication=off`.
9. The new shapes are the code `publication_off`, the `context materialize` verb and its answer, the `publication` field, the registry column and the poll's ineligibility reason. No other new code.
10. An ordinary registration behaves as before. Every existing answer, golden and test keeps its result, except the named edits and the new fields.

## Acceptance And Exit Evidence

| # | Contract | Proof | Status |
| --- | --- | --- | --- |
| A1 | 1, 4, 5 | The ticket's journey in the `cli` target, in a clone whose configuration names a remote it lacks: `repo enable` without the flag refuses `invalid_remote` as before; `repo enable --local-only` registers; `ticket create`, `ticket save` and `comment add` succeed with `publication: not_requested`; `operation list` is empty; `remote_operation_records` has no row; every refused command of contract 4 answers `publication_off` with the remote tables unchanged | planned |
| A2 | 4 | The gate's table as a library test: every command, with publication on and off, against the expected answer, and the table pinned as a total partition | planned |
| A3 | 1, 2 | `repo enable` rows: no remote, a missing remote, an HTTPS remote, an unconfigured repository, `integration: pull_request` refused, a pull-request clone registered, the other and the same setting on a registered root, and the request digest unchanged without the flag | planned |
| A4 | 3 | The migration adds the column once, keeps existing rows `on`, and a registration's setting survives `index refresh` | planned |
| A5 | 5 | `comment add` with publication off: `not_requested`, no pending reason, nothing in `operation list`, and `operation resume` of it answering `publication_off` | planned |
| A6 | 6 | The library's poll with publication off writes nothing (the polling state compared before and after), and the automatic eligibility answers not eligible | planned |
| A7 | 7 | `context materialize` as a table-driven library test: a ticket and a document branch, an existing worktree, no branch, a nonconforming tree, a tree without the item, a branch checked out elsewhere, a root off its primary or dirty, an unfinished close and an unfinished poll materialization, a leftover `complete` poll record; and the CLI answer in the `cli` target | planned |
| A8 | 8 | `repo inspect` and `repo list` goldens with the field, and their human lines | planned |
| A9 | 9 | The code's registration, schemas and enumerations, the `publication_off` and `context_materialize` goldens, the catalog and help | planned |
| A10 | 10 | The amended contracts, audit and skills; the tests that parse them pass | planned |
| A11 | 10 | The static gates, the fast tier and the SSH targets AGENTS.md's table selects, once at review-ready | planned |

## Product-Owner Decisions

All of 2026-12-04.

1. **`context materialize` is a CLI verb over a local branch.** A library operation and the verb `context materialize --repo R --id <ID>` create the worktree of an existing local `manyhands/<kind>/<ID>` branch, after checking that its tree conforms and holds the item; idempotent; in any registration; tickets and documents. A worker's sandbox can call it through `manyhands-cli`, and a person whose local-only clone fetched by hand has a way in. Chosen over the library only, which would leave a local-only person no way to open a fetched item, and over also taking a remote-tracking ref, which overlaps vh-0tcrp and adds rows.
2. **The setting changes only by `repo remove` and `repo enable`.** An enable on a registered root with the other setting answers `invalid_input` and writes nothing. A local-only registration never has remote operations, so nothing can be stranded. Changing it in place is left to vh-0tcrp. Chosen over switching in place, which would have to refuse or settle unfinished remote operations, conflicts and lifecycle records first.
3. **Close and promote answer `publication_off`** before they observe anything, the same code the synchronizations give. Chosen over a lifecycle blocker inside `recovery_required`, whose top-level code would say recovery is needed when it is not.
4. **The desktop skips polling and shows nothing new.** The automatic poll's eligibility says no, so the scheduler never polls a registration with publication off; otherwise only compile-level arms. Showing or choosing the setting in the desktop is left to vh-0tcrp. Chosen over showing it on the repository row (more desktop work and an on-screen check) and over no change (an automatic poll would fail at every interval).
5. **The design outline was approved for drafting** ("write them"): Parts A to F with the names `repo enable --local-only`, `repositories.publication`, `publication_off`, the publication gate and its Refused list (including `remote select`, the host verbs, `context retire`, `context cleanup`, `ticket withdraw-closure`, `item resolve-history` and `operation resume` of a remote operation), `comment add`'s `not_requested`, `context materialize` and the `publication` field; and the constraints stated before it: the flag joins the request digest only when given, it skips the eligibility check, `integration: pull_request` on a new setup is `invalid_input`, the column is added by a migration that checks the column itself, `publication_off` is blocked with exit 3 and recovery `none`, and the tests are library tests first, then the `cli` target, with no SSH case.
6. **Managed documents.** These documents are authored as Manyhands managed documents and published with `item sync`, so the owner reviews them in the desktop; the execution ledger stays on the ticket branch (the owner's instruction of 2026-11-25).

## Known Limits

- K-1: The setting lives in the registry. A registry replaced as corrupt loses it, and `index rebuild` of a removed root registers it again with publication on; an older build ignores the column. A worker's data directory is rebuilt for every run, so it never meets either; a person who meets one runs `repo remove` and `repo enable --local-only` again. `01M4JXSRK386P4KBKFX5VV5C4K` would keep settings across a replaced index.
- K-2: A registration with publication off cannot synchronize, poll, close, promote, withdraw a closure, clean up or retire a context. Its work leaves through another clone (the factory's dispatcher fetches it from the worker) or after `repo remove` and an ordinary `repo enable`.
- K-3: `context materialize` takes a local branch only. A person who fetched an item's branch by hand creates the local branch with Git first (vh-0tcrp).
- K-4: The desktop neither shows nor sets the setting (vh-0tcrp). In a registration with publication off it never polls, and its synchronize, close and promote actions show `publication_off` as a refusal.
- K-5: The MVP RFC's local-only repository, a publishing registration with no publication remote, is unchanged: its comments report publication pending and its close and promote integrate locally with publication pending.
- K-6: Changing the setting drops the registration's index and remote state, as `repo remove` does today.
- K-7: `context materialize` records no publication evidence. In a publishing registration the next poll classifies the new context as it classifies any context.

## Open Questions

None at this revision.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | A direct `repo enable` refuses `invalid_remote` when the configuration names a remote the clone lacks or an HTTPS one, though it contacts nothing | settled | `--local-only` skips the eligibility check (contract 1; ticket scope) | `bind/repo.rs` 693-701 and 1014-1020; `repository.rs` about 6822-6831 |
| Planning | `item sync` reserves the remote row before the endpoint fails and leaves it held; `poll once` updates the polling row before it refuses | settled | The gate refuses before any registry write; the library's poll refuses before `observation_plan` (contract 4, 6) | `remote/sync.rs` 4650-4652; `remote/poll.rs` 1833-1871 |
| Planning | "Local-only" already means a repository with no publication remote, publication pending | ruling | The documents say "publication off" for the new setting and keep the old meaning (design R-1, K-5) | `mvp-rfc.md` 274-276; `canonical-content-and-comment-schema.md` 80; `cli-contract.md` 1196 |
| Planning | Nothing in the library creates a worktree for an existing local branch outside a close, and the poll materializes from a tracking ref only | decision | `context materialize` over a local branch (decision 1) | `remote/poll.rs` 1064-1075; `repository.rs` 2691 `context_at_commit` (private) |
| Planning | Whether the setting can change after registration | decision | Only by `repo remove` and `repo enable` (decision 2) | `registration_removal.rs` 379-383 |
| Planning | How close and promote refuse | decision | `publication_off` (decision 3) | `bind/lifecycle.rs` 621-627 |
| Planning | The desktop's automatic poll calls the library directly, outside the boundary | decision | Eligibility says no; the scheduler skips (decision 4) | `desktop/services/mod.rs` 337-345 |
| Planning | Which commands the gate refuses beyond synchronizations, close and promote | decision | Every command that reaches the publication remote or reserves the remote row, and `remote select` (decision 5) | design Baseline Facts |
| Planning | `context prepare`'s root check reads only the configuration file, and it answers `ok` for an existing worktree | ruling | `context materialize` keeps the configuration-file check (design R-15, narrowing the outline's "clean") and answers `already_applied` for an existing worktree, as the outline said (design R-19) | `src/repository.rs` about 2533; `bind/context.rs` about 282 |
| Planning | The registry has no schema version; Cycle 01 also migrates | settled | A migration that checks the column; only the text of `migrate_registry`'s tail can collide | `discovery.rs` 2559-2762, 2805-2807 |
