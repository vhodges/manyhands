---
id: 01M91G3HP4PRB8HNGCWMNCZ2T2
title: 'Wave 07 Cycle 03: Local-Only Registrations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 03: Local-Only Registrations

Ticket: vh-fz92n (`01M91AM0JEM7MB1FCV6CQ8P1WB`), branch `manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 03 design](../plans/2026-12-04-wave-07-cycle-03-local-only-registrations-design.md). Plan: [Cycle 03 implementation plan](../plans/2026-12-04-wave-07-cycle-03-local-only-registrations-implementation.md).

Status: **draft**, revision 2. Revision 1 had two independent reviews; revision 2 has not been reviewed yet. Nothing has been implemented or run.

Revision history:

- Revision 1 (Cycle document `a1b0b651`, design `a3ad904d`, plan `5099d73c`): first draft, after the owner's decisions 1 to 6.
- Revision 2: two independent reviews of revision 1 (source and feasibility: 0 Blocking, 4 Important, 15 Minor; contract, consistency and completeness: 1 Blocking, 13 Important, 17 Minor), each finding checked against the source or its authority before it was applied, and the owner's decisions 7 and 8.

## Purpose And Authority

This is the third Cycle of Wave 07. A registration can have publication off. `repo enable --local-only` registers a clone without a usable publication remote, key or host trust, also when its committed configuration names a remote the clone lacks. In such a registration every write is local and leaves nothing pending: saves and comments are recorded and stop there. Every verb that would reach the publication remote or reserve the repository's remote row answers a new code, `publication_off`, before it writes anything, and so do close and promote. A new verb, `context materialize`, creates an item's worktree from a branch the clone already has, without a poll. `repo inspect` and `repo list` show the setting. The factory's workers use all of it from Cycle 06 on: a worker's clone, rebuilt from a pack in the sandbox for every run, is registered local-only and its ticket's worktree is materialized, so an agent's saves and comments stay in the sandbox until the dispatcher checks and publishes them.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`: decision 5; sections "Today" (Publication), "Approaches considered" (B and D), "The dispatcher" (Before a run, step 3), "Workers" (Agents' writes), "Registry and index", "Testing" and "Left to planning" (the first item).
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.2, approved 2026-12-04: `MH-DISPATCH-002` (agents cannot publish; their saves and comments are recorded locally) and `MH-TRUST-001`.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The [CLI contract](../RFC/cli-contract.md), the [Git workflow RFC](../RFC/git-workflow-and-conflict-recovery.md) the [index RFC](../RFC/repository-index-persistence-and-refresh.md) and the [runtime RFC](../RFC/application-runtime-and-polling.md), each amended by this Cycle (design D-1 to D-3 and D-7).
6. The [MVP RFC](../RFC/mvp-rfc.md)'s "local-only" repository, one with no publication remote whose publication is reported pending, which this Cycle leaves as it is and tells apart from publication off (design R-1).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04 |
| Ticket branch holds current main | `origin/main` `cb3721d7` merged at `ef83bebd` (merged, not rebased; pushed) |
| Dependencies | none |
| Running beside it | vh-9h0d1 (Cycle 01), in another session. Shared files: `src/repository/discovery.rs` (Cycle 01 extends `ITEM_READ_COLUMNS`; this Cycle adds a migration at the end of `migrate_registry`), `src/results.rs` and `src/results_tests.rs` (Cycle 01's problem codes, this Cycle's result code), the enum pins of `tests/read_contract.rs`, the help goldens, the CLI contract, the index RFC and both skill trees. Whichever merges second resolves the text and re-counts; neither changes the other's contract. |
| Dependents | vh-eqzn3 (Cycle 06, the dispatcher) and vh-pwd36 (Cycle 07, workers) use the setting and `context materialize` |
| Overlapping open tickets | vh-0tcrp (registration without a remote or key: this Cycle delivers the part the factory needs, and the ticket is updated at closure with what is left); `01M4JXSRK386P4KBKFX5VV5C4K` (split the local database so settings survive index failures: until then the setting is lost with a replaced registry, K-1); vh-hrbr4 (the poll's `complete` materialization record left after a close: `context materialize` refuses only an unfinished record, design Part D); `01M5E7EPQ11P487GBG2Q9MTVF6` (registering without a Git identity: not needed here, since a worker sets its identity in its clone's Git configuration) |
| Deployments | none: no registration has publication off before this Cycle |

## Scope

1. **The setting and the flag** (design Part A): the registry's `repositories.publication`, `on` or `off`, default `on`, never committed; `repo enable --local-only` sets it, without the publication remote's eligibility check that refuses a clone today.
2. **The publication gate** (Part B): a total table of the boundary's commands, beside the setup gate, that refuses with `publication_off` every command that would reach the publication remote or reserve the remote row, close and promote among them, before any registry write; the library's poll refuses the same way, and the automatic poll's eligibility says no, so the desktop never polls such a registration.
3. **Local comments** (Part C): `comment add` records its checkpoint and stops, with nothing pending.
4. **`context materialize`** (Part D): a new verb that creates an item's worktree from its existing local branch.
5. **Reads** (Part E): `repo inspect` and `repo list` show the setting.
6. The amendments to the CLI contract, the Git workflow RFC, the index RFC, the runtime RFC, the API audit and the skills (design D-1 to D-7).

## Explicit Exclusions And Downstream Obligations

- **The factory's use of it** is Cycle 06's (vh-eqzn3) and Cycle 07's (vh-pwd36): the pack, the clone made from it inside the sandbox, which refs that clone holds, and the commands the sandbox runs.
- **Changing the setting in place** (decision 2), **the desktop showing or choosing it** (decision 4), **materializing from a remote-tracking ref** (decision 1) and **other transports** stay with vh-0tcrp.
- **A publishing registration without a publication remote** is unchanged: its comments still report publication pending (`no_publication_remote`) and its close and promote still integrate locally (K-5).
- **No change to the transport, the key verbs or the host-trust model, and no change to what any remote operation does in a registration with publication on.** The gate stops commands before they reach them; the library's poll, its eligibility, `host observe` and a comment's publication gain an early refusal or stop for publication off only.
- **Publication off is not a trust boundary** (decision 8). It keeps an honest agent's writes local and leaves nothing half-published or reserved. It does not stop a hostile one: an agent owns its worker's registry and could `repo remove` and enable it again with publication on. What stops a worker publishing is that its sandbox holds no key (`MH-TRUST-001`, Cycle 07) and that the dispatcher's guard checks everything it publishes (`MH-DISPATCH-002` and `-003`, Cycle 05). This Cycle's part of `MH-TRUST-001` is that a local-only registration needs no key or host trust.
- **No SSH case.** Nothing here reaches the transport, so the SSH-harness targets run only as AGENTS.md's table selects them, once at review-ready.

**Notes to leave on other tickets at approval** (the planning skill's step 9): vh-eqzn3 and vh-pwd36, the verb names and answers they build on (`repo enable --local-only`, `context materialize`, `publication_off`), and `context materialize`'s preconditions: the clone registered first, its root on the primary branch with the configuration file unchanged, the ticket's branch a local branch `manyhands/ticket/<ID>` checked out nowhere else, and no unfinished record of the ticket; and that publication off is not the trust boundary (decision 8); vh-0tcrp, what this Cycle delivered and what is left of it.

## Departures From The RFC And The Ticket

- The RFC's decision 5 names "synchronizations and polls" and close and promote. The gate also refuses the other commands that reach the publication remote or reserve the remote row (the host verbs with `--repo`, `context retire`, `context cleanup`, `ticket withdraw-closure`, `item resolve-history`, and `operation resume` of a remote operation), and `remote select`, whose only use is to publish (decision 5).
- The ticket's "the library shape for materializing a ticket's worktree": a CLI verb as well, for documents as well as tickets, in any registration (decision 1).
- The RFC's "close and promote refuse": with `publication_off`, before the lifecycle observes anything (decision 3).

## Required Contract

1. **(owner's eye)** `repo enable --local-only` registers the repository with publication off. It needs no publication remote, key, host trust or network, and registers a clone whose configuration names no remote, a remote the clone lacks, or a remote whose URL is not SSH. On a repository with no configuration it writes the "Initialize Manyhands" commit as a direct enable does, and refuses a named remote the clone lacks as a direct enable does (`invalid_remote`), since that writes the committed configuration every clone reads. When the enable would set up pull-request mode, explicitly or by a forge's default, it answers `invalid_input`; a clone already configured for pull requests registers. Without the flag, `repo enable` is unchanged, and a request recorded before this Cycle replays as it did.
2. **(owner's eye)** On a root already registered, `repo enable` with the other setting answers `invalid_input` and writes nothing, before any check of the remote; with the same setting it answers as today (`already_applied`, or `invalid_remote` for an on registration whose remote is ineligible). The setting changes only by `repo remove` and `repo enable` again (decision 2).
3. The setting lives in the registry and is never committed: no configuration file gains a key for it. Every registration made before this Cycle reads `on`, and `index refresh` and `index rebuild` of a registered root keep the setting.
4. **(owner's eye)** In a registration with publication off, these commands answer `publication_off` (blocked, exit 3, recovery `none`) and leave the remote tables, the operation journals and the lifecycle records as they were: `item sync`, `repo sync`, `poll once`, `item republish`, `item resolve-history`, `conflict resolve`, `host observe`, `host approve` and `host replace` with `--repo`, `context retire`, `context cleanup`, `ticket close`, `ticket withdraw-closure`, `document promote`, `remote select`, and `operation resume` of a comment, a lifecycle record, a synchronization or a remote row. A refusal records no request and changes no effect. Every other command works as in an ordinary registration, except as contracts 2 and 5 say.
5. **(owner's eye)** In such a registration `ticket create`, `ticket save`, `document create`, `document save` and `comment add` work and leave nothing pending: their answers say `publication: not_requested`, `operation list` lists nothing for them, and no row is written to `remote_operation_records`.
6. **(owner's eye)** The library's poll refuses a registration with publication off before it writes anything, and the automatic poll's eligibility answers not eligible for it, so the desktop never polls it. The desktop shows nothing new (decision 4).
7. **(owner's eye)** `context materialize --repo R --id <ID>` creates `.manyhands/worktrees/<ID>` for the existing local branch `manyhands/ticket/<ID>` or `manyhands/document/<ID>`, in any registration, and answers `ok` with the new context, after which the item reads and writes as any active item does. It needs the root on its primary branch with its configuration file unchanged (decision 7; other changes in the root do not matter), the branch checked out nowhere else, its tree conforming and holding that item, the ticket not closed on the primary or on its own branch, and no unfinished close, withdraw, promote, cleanup, retirement or poll materialization of the item. It answers `already_applied` when that worktree is already there on that branch, `item_not_found` when no such branch exists, and otherwise refuses with nothing created (design Part D). It takes no remote-tracking ref (decision 1).
8. **(owner's eye)** `repo inspect` (for a registered root) and `repo list` give `publication`, `on` or `off`; human output says `Publication: off` and `publication=off`.
9. The new shapes are the code `publication_off`, the `context materialize` verb and its answer, the `publication` field, the registry column and the poll's ineligibility reason. No other new code.
10. An ordinary registration behaves as before. Every existing answer, golden and test keeps its result, except the named edits and the new fields.

## Acceptance And Exit Evidence

| # | Contract | Proof | Status |
| --- | --- | --- | --- |
| A1 | 1, 4, 5 | The ticket's journey in the `cli` target, in a clone whose configuration names a remote it lacks: `repo enable` without the flag refuses `invalid_remote` as before; `repo enable --local-only` registers; `ticket create`, `ticket save`, `document create`, `document save` and `comment add` succeed with `publication: not_requested`; `operation list` is empty; `remote_operation_records` has no row; every refused command of contract 4 answers `publication_off` with exit 3 and the remote tables unchanged | planned |
| A2 | 4 | The gate's table pinned as a total partition; every Refused command executed and, when confirmed, prepared at the library boundary in an off registration, answering `publication_off` twice for the same request, with no request record, every effect `not_requested`, `data` null and the remote, journal and lifecycle tables unchanged; the acceptance check on its own; and every Carries command that touches remote or registry state (`remote add`, `remote remove`, `remote resolve-history`, `repo setup-cancel`, `operation abandon`, the poll settings, `context release`, `index refresh`, `index rebuild`) executed in the off registration with `remote_operation_records` and the remote tables unchanged | planned |
| A3 | 1, 2, 3 | `repo enable` rows: no remote, a missing remote, an HTTPS remote, an unconfigured repository (its configuration holding no publication key), an unconfigured repository naming a remote the clone lacks (`invalid_remote`), an intended pull-request setup refused, a pull-request clone registered, the other and the same setting on a registered root (the other refused before the remote check), the domain's own refusal of the other setting, an interruption after the "Initialize Manyhands" commit finished by the same request, and the request and state digests of an enable without the flag unchanged | planned |
| A4 | 3 | The migration adds the column once and keeps existing rows `on`; `index refresh` and `index rebuild` of a registered root keep `off`; `index rebuild` of a removed root registers it `on` (K-1) | planned |
| A5 | 5 | `comment add` with publication off: `not_requested`, no pending reason, nothing in `operation list`, the same request replaying the same answer, and `operation resume` of it answering `publication_off` | planned |
| A6 | 6 | The library's poll with publication off writes nothing (the polling state compared before and after), the automatic eligibility answers not eligible with an injected clock, and the desktop's scheduler reads it as not polled | planned |
| A7 | 7 | `context materialize` as a table-driven test through the library boundary, in an on and an off registration: a ticket and a document branch, then `ticket save` and `comment add` on the item; an existing worktree; no branch; both kinds' branches; a nonconforming tree; a tree without the item; a branch checked out elsewhere; the root off its primary; its configuration file modified; an unrelated modified file (still created); a ticket closed on the primary and one closed on its own branch; an unfinished close, retirement and poll materialization; a leftover `complete` poll record; the same request replayed; an interruption after the worktree, finished by the same request and by `operation resume`; and the CLI answer in the `cli` target | planned |
| A8 | 8 | `repo inspect` and `repo list` goldens with the field, an unregistered root's `null`, and their human lines | planned |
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
7. **`context materialize` checks only the configuration file of the root**, as `context prepare` does: the root must be on its primary branch with its configuration file unchanged, and other changes in the root do not stop it, since creating a worktree does not touch them. This narrows decision 5's "on its primary and clean" (after review round 1). Chosen over requiring the whole root clean, which no other authoring verb requires.
8. **Publication off is not a trust boundary, and the documents say so** (after review round 1). It keeps an honest agent's writes local; the boundary is the sandbox without a key (Cycle 07) and the dispatcher's guard (Cycle 05). Stated as an exclusion; no behaviour changes. Chosen over leaving it unsaid.

## Known Limits

- K-1: The setting lives in the registry. A registry replaced as corrupt loses it, and `index rebuild` of a removed root registers it again with publication on; an older build ignores the column and treats the registration as on, so it would poll, synchronize, close and promote it. A worker's data directory is rebuilt for every run, so it never meets either; a person who meets one runs `repo remove` and `repo enable --local-only` again. `01M4JXSRK386P4KBKFX5VV5C4K` would keep settings across a replaced index.
- K-2: A registration with publication off cannot synchronize, poll, close, promote, withdraw a closure, clean up or retire a context. Its work leaves through another clone (the factory's dispatcher fetches it from the worker) or after `repo remove` and an ordinary `repo enable`.
- K-3: `context materialize` takes a local branch only. A person who fetched an item's branch by hand creates the local branch with Git first (vh-0tcrp).
- K-4: The desktop neither shows nor sets the setting (vh-0tcrp). In a registration with publication off it never polls, and its synchronize, close and promote actions show `publication_off` as a refusal.
- K-5: The MVP RFC's local-only repository, a publishing registration with no publication remote, is unchanged: its comments report publication pending and its close and promote integrate locally with publication pending.
- K-6: Changing the setting drops the registration's index and remote state, as `repo remove` does today.
- K-7: `context materialize` records no publication evidence. In a publishing registration the next poll classifies the new context as it classifies any context.
- K-8: A `context materialize` whose context was made but whose request record was never finished (a process lost between the two) runs again as new and answers `already_applied`, not `ok`; the context is the one it made.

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
| Planning | `context prepare`'s root check reads only the configuration file, and it answers `ok` for an existing worktree | decision, ruling | The configuration-file check (decision 7, after round 1); `already_applied` for an existing worktree, as the outline said (design R-19, K-8) | `src/repository.rs` about 2533; `bind/context.rs` about 282 |
| Planning | The registry has no schema version; Cycle 01 also migrates | settled | A migration that checks the column; only the text of `migrate_registry`'s tail can collide | `discovery.rs` 2559-2762, 2805-2807 |
| Review round 1, source and feasibility | 0 Blocking, 4 Important, 15 Minor | — | All resolved in revision 2; see the design's Review Record | This revision |
| Review round 1, contract and consistency | 1 Blocking, 13 Important, 17 Minor | — | All resolved in revision 2, with decisions 7 and 8 | This revision |
| Review round 1, contract | A2 claimed every command was run, but only the Refused ones were; a `Carries` command that reaches the remote had no executed proof | correction | The remote-adjacent `Carries` commands run in the off registration (A2, design P3) | design Part B |
| Review round 1, contract | Publication off read as a security control, though an agent owns its worker's registry | decision | An exclusion says it is not the trust boundary (decision 8) | PRD `MH-DISPATCH-002`, `MH-TRUST-001` |
| Review round 1, both | The preview's details are shared with `repo create`, so a required field would change every create and enable preview and its human text | ruling | The field appears only when `--local-only` is given (design R-24) | `bind/repo.rs` about 1805, 1897; `human_admin.rs` about 101 |
| Review round 1, both | The recovery tables' families hold only some refused verbs | ruling | Rows only for family verbs; the gate's own table documents the rest (design R-21) | `tests/cli/recovery_tables.rs` about 91-98, 425-433 |
| Review round 1, source | `context materialize`'s kind, found only in `prepare`, is lost on re-entry and replay | ruling | Found in `settle_target`, kept in the record's position (design R-25) | `reenter.rs` about 92-195; `replay.rs` about 88 |
| Review round 1, contract | An enable without the flag on an off clone with a missing remote could answer `invalid_remote` before the setting check | correction | The setting is compared before the remote (contract 2, design R-23) | `bind/repo.rs` about 1014-1048 |
| Review round 1, contract | The runtime RFC says the scheduler polls every repository with an SSH publication remote | correction | A dated amendment (design D-7) | `application-runtime-and-polling.md`, "Desktop background worker" |
