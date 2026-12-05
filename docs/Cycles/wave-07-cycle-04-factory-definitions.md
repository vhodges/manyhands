---
id: 01M945PFB20KABZHQ30V1YM6B1
title: 'Wave 07 Cycle 04: Factory Definitions'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 04: Factory Definitions

Ticket: vh-r0fxr (`01M91AM397WJBTKNPQ4TMS3ZZ5`), branch `manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 04 design](../plans/2026-12-05-wave-07-cycle-04-factory-definitions-design.md). Plan: [Cycle 04 implementation plan](../plans/2026-12-05-wave-07-cycle-04-factory-definitions-implementation.md).

Status: **draft**, revision 2, not yet independently reviewed.

Revision history:

- Revision 1 (Cycle document `1f0386f8`, design `a7f4d600`, plan `c0988aaf`): first draft, after the owner's decisions 1 to 7.
- Revision 2: two independent reviews of revision 1 (source and feasibility: 1 Blocking, 8 Important, 12 Minor, 4 suspected; contract, consistency and completeness: 2 Blocking, 20 Important, 10 Minor, 6 owner questions), each finding checked against the source or its authority before it was applied, and the owner's decisions 8 to 11.

## Purpose And Authority

This is the fourth Cycle of Wave 07. A repository opts into the factory by committing `.manyhands/factory/`: one `workflow.toml` and one `agents/<name>.md` per agent. This Cycle parses and validates those files, works out which definition set governs each registered repository (its own, a hub's, or a conflict between two), and gives people commands to add and change agents and queues, to read definitions and queues, and to approve definitions on their machine. Nothing runs an agent yet: the dispatcher is Cycle 06's. What this Cycle builds is what the dispatcher and the guard read: the parsed workflow and agents, the governance of each repository, and which definition files wait for the operator's approval.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`: decisions 9, 10 and 16; sections "Definitions", "The factory directory" (the store's approvals), "The dispatcher" (a hub in pull-request mode), "The approval check" (step 5), "Safety rails, notices and operating commands" (the command table), "Registry and index" (the store is its own file) and "Testing".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.2, approved 2026-12-04: `MH-WORKFLOW-001`, `MH-AGENT-001`, `MH-AGENT-002`, `MH-AGENT-003`, `MH-FIELD-005`, `MH-FACTORY-001`, `MH-OPS-001` (viewing a queue, listing agents, approving a waiting definition) and `MH-TRUST-003` (these commands work on every platform).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The [CLI contract](../RFC/cli-contract.md) and the [canonical content schema](../RFC/canonical-content-and-comment-schema.md), each amended by this Cycle (design D-1 and D-2).
6. Wave 07 Cycle 01's Cycle document (decision 8: an empty list in a filter is no condition, so a definition's empty list is refused here) and its library filter type `TicketFilter`.

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04 |
| Ticket branch holds current main | `origin/main` `bf58dbc1` merged at `ced86d39` (merged, not rebased; pushed) |
| Dependencies | vh-9h0d1 (Cycle 01, ticket fields), closed and merged at `831efe63`: `TicketFilter`, `PresenceFilter`, `is_valid_queue`, `is_valid_identity`, `PRIORITY_MAX` |
| Running beside it | vh-s86v0 (Cycle 02, the desktop's fields), planned in another session (Cycle document `01M94602PC8W2RY0SFA7R86HK8`, design `01M94603H1QT04Y4W3KBEKBPCZ`, plan `01M94604BQ1RD3TZBA1HVTZFFN`). Its files are `src/desktop/` and `src/drafts/`. Shared: this Cycle's new operation kind adds a row to the desktop's activity wording table (`src/desktop/model/activity/copy/states.rs`, design E-23), and the definitions' queues join Cycle 02's queue suggestions (scope item 7). Both sessions message each other before any Cargo command and before editing the Wave 07 document. |
| Dependents | vh-j4qek (Cycle 05, the guard and the approval check) reads the workflow's approval status, reserved statuses and fields, `may_set` and the `close` status; vh-eqzn3 (Cycle 06, the dispatcher) evaluates `take`, fills prompts, reads governance and approval state, and extends the store; vh-pv168 (Cycle 08) writes this project's definitions and the `manyhands-factory` skill |
| Overlapping open tickets | none found that edit `.manyhands/factory/`, the catalog's new resources or a factory store |
| Deployments | none: no repository has `.manyhands/factory/` before this Cycle |

## Scope

1. **Definitions** (design Part A): `workflow.toml` and `agents/<name>.md` parsed from Git objects at a branch tip and validated, with every fault reported as a problem; an agent's `take` alternatives built as Cycle 01's `TicketFilter` values plus the two factory conditions, parsed and validated here and evaluated by Cycle 06; prompt templates and their placeholders.
2. **Definition sets and governance** (Part B): the URL normalisation of `serves`, a set's coverage of registered repositories, and each repository's governance.
3. **The store and approval** (Part C): `store.sqlite3` in the factory directory, one approved version per definition file (decision 1), which files wait at a tip, and the diff from the approved version.
4. **Writes** (Part D): `agent add`, `agent save`, `queue add` and `queue save` commit one file to the registered root's primary and do not publish; they refuse in a pull-request repository with a new code, `pull_request_mode` (decision 5); a write records approval of what it wrote only when the file it replaced was approved or absent (decision 2).
5. **Reads** (Part E): `agent list`, `agent show` and `agent check` read the root's local primary and mark each file published or not (decision 3); `queue list` and `queue show` read every repository registered in the data directory in use.
6. **`factory approve`** (Part F): lists the definition files waiting in the factory's own data directory, each with a diff, and approves by digest (decision 8).
7. **The desktop's queue suggestions** (Part E): a library read of the queue names a repository's governing workflow declares. The wiring into Cycle 02's suggestions is done by whichever of the two Cycles runs `ticket close` second, by one rule both Cycles' documents state: each checks `origin/main` immediately before its own close, after review approval, and tells the other session it is about to close; if it finds the other Cycle merged, it first does the wiring as a small task, with its changed tests, a review of that task and the owner's re-approval, and then closes. If Cycle 02 has already merged when Task 9 starts, Task 9 does the wiring then.
8. The amendments to the CLI contract, the canonical content schema, the Implementation Queues RFC and PRD, the API audit and the skills (design D-1 to D-6).

## Explicit Exclusions And Downstream Obligations

- **Running agents** is Cycle 06's (vh-eqzn3): choosing work, evaluating `take` (including `person_commented_since` and `changed_since`, and the rules that the dispatcher never takes a ticket in no queue, blocked, closed or closing), filling prompts with real values, pausing agents for a conflict, an invalid set, incomplete governance (decision 9) or a waiting approval, and telling the operator. This Cycle gives it the parsed definitions, the governance and the waiting state as library calls (design Part G).
- **The factory directory's creation**, `factory.toml`, `factory setup` and the rest of the store (runs, ticket state, published commits, first-seen order, control requests) are Cycle 06's. This Cycle never creates the factory directory; it creates `store.sqlite3` inside one that exists, with only the approvals table and a migrations table that Cycle 06 extends.
- **The guard and the approval check** are Cycle 05's (vh-j4qek). They read the workflow types defined here.
- **This project's own definitions** and the `manyhands-factory` skill are Cycle 08's (vh-pv168).
- **Workflow keys other than queues** (statuses, the approval status, reserved statuses and fields, actions, `serves`) have no command: they are edited by hand and committed, and wait for `factory approve` like a pulled change (decision 6).
- **Removing** an agent or a queue has no command: it is a hand edit. A removed file waits for nothing, since an absent definition runs nothing.
- **Approval state in the reads**: `agent list`, `agent show` and `agent check` do not show whether a file is approved; `factory approve` does.
- **Native platforms**: the native Build workflow, after merge and with the owner's dispatch, is the evidence for K-16 on macOS and Windows; this Cycle's local gates run on Linux.

## Departures From The RFC And The Ticket

- **`serves` is per set, not per agent.** PRD `MH-AGENT-001` has an agent definition name "any other repositories it serves", and `MH-AGENT-003` pauses one agent name when two definitions of it cover a repository. RFC decision 9 states `serves` once, in the workflow, and the RFC pauses every agent of a repository that two sets cover. This Cycle follows the RFC. Since a set without a workflow is invalid (K-6), "covered by two sets" is "covered by two workflows", the PRD's second case. The PRD gains an amendment note (design D-4).
- **What a write approves** (decision 2). The RFC says "`agent` and `queue` commands record approval of what they wrote". A write records it only when the file it replaced was absent or was the approved version; otherwise the file still waits, so that a write never approves a pulled change nobody reviewed. PRD `MH-AGENT-002`'s second bullet is narrowed the same way (design D-4).
- **Which tip the reads use** (decision 3), **and what they check** (decision 10). The RFC reads definitions "from the tip of the primary branch as last fetched into the dispatcher's clone", and says all seven `agent` and `queue add|save` commands need the primary checked out and clean and refuse in a pull-request repository. The dispatcher and `factory approve` read the published primary. The `agent` reads read the root's local primary ref, which the writes commit to, say for each file whether it matches the published primary, and check neither the checkout nor the mode: they read refs, not the working tree. Only the four writes check them.
- **The refusal in a pull-request repository** gets a new code, `pull_request_mode` (decision 5); the RFC names none.
- **`readiness` in `take`** takes only `ready`. The RFC lists readiness among the conditions, but also says the dispatcher never takes a blocked ticket, so `blocked` could never match (design R-9).
- **The desktop's queue suggestions** are not in this Cycle's ticket. Cycle 02's ticket gives them to whichever Cycle lands second (scope item 7).

## Required Contract

K-1. **Files.** Definitions are `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/<name>.md`, read from Git objects at a branch tip, never from the working tree. Only a regular blob (mode `100644`), valid UTF-8, at most 256 KiB, is read; anything else at those paths is a problem and the file is invalid. Another path under `.manyhands/factory/` is reported (`unexpected_path`) and invalidates nothing. A repository with nothing under `.manyhands/factory/` at the tip has no definitions and behaves as before (PRD `MH-FACTORY-001`). Every fault in a file is reported, each with its location in the file, not only the first.

K-2. **The workflow.** `statuses` (required, a non-empty list of distinct statuses), `approval` (required, one of `statuses`), `reserved_statuses` and `reserved_fields` (optional, non-empty lists when present; statuses from `statuses`, fields as front-matter keys), `serves` (optional, a non-empty list of SSH URLs), `[[queue]]` tables with `name` (Cycle 01's queue rule, unique in the workflow) and `owner` (Cycle 01's identity rule), and `[actions]` mapping a status from `statuses` to `close` or `notify`. The reserved statuses are the approval status and `reserved_statuses`; the reserved fields are `queue`, `assignee`, `worker`, `worker_since` and `reserved_fields`. `close` is attached to at most one status (RFC "The approval check", step 5: "the one the `close` action is attached to"), never to a reserved one. An unknown key anywhere is a problem (decision 4). A workflow with any problem except those that invalidate nothing (the problem table of design Part A) is invalid, and its set's agents do not run.

K-3. **Agents.** The name is the file stem: a lowercase letter, then lowercase letters, digits and hyphens, at most 64 characters. Front matter is YAML between `---` lines starting at byte zero, as an item's is; the body after it is the prompt and must not be blank. Keys: `harness` (required, a name of the same form), `model` (optional text), `may_set` (optional, a non-empty list of statuses from the workflow, none reserved) and `take` (required, a non-empty list of alternatives). An unknown key is a problem (decision 4), `manyhands_managed` included. An agent with any problem is invalid and does not run.

K-4. **`take`.** Each alternative is a non-empty mapping. A ticket matches an agent when it matches any alternative, and an alternative when every condition in it holds. Conditions: `queue`, `status`, `type`, `project`, `team` and `assignee`, each a non-empty list meaning "any of"; `no_assignee: true`, not with `assignee`; `priority`, a non-empty list of integers from 0 to 2147483647; `readiness: ready`; `metadata`, a non-empty mapping of a custom front-matter key to a scalar (text, integer or boolean, compared as its text, as `--metadata key=value` compares), keys Manyhands owns refused; `person_commented_since: true`; `changed_since: <agent>`, naming an agent of the same set. An unknown condition is a problem. Statuses must be in the workflow's `statuses`, queues and identities must pass Cycle 01's rules. Each alternative is available to Cycle 06 as a `TicketFilter` with readiness `Ready` and closure `Open` (which, as in Cycle 01, includes closing tickets) plus its factory conditions; the rules that the dispatcher never takes a ticket in no queue, closed or closing stay Cycle 06's.

K-5. **Prompts.** The placeholders are `{ticket}`, `{slug}`, `{title}`, `{repo}`, `{worktree}`, `{agent}` and `{worker}`; `{{` and `}}` are literal braces; any other brace is a problem. The library fills a template from given values (Cycle 06 supplies them).

K-6. **Definition sets and governance.** A set is one repository's `.manyhands/factory/` at the tip read; it exists when that tip holds a `workflow.toml` or any agent file, and one with agents and no workflow is invalid. A set covers its own registration, and every registered repository whose publication remote URL equals one in its `serves` after normalisation (K-7). A set whose workflow parses covers by its `serves` even when it is invalid, so a broken hub pauses its repositories rather than leaving them to another set. A set held by a registration in pull-request mode covers no other registration (RFC "The dispatcher": a hub in pull-request mode serves none). Two registrations with one URL whose definition files are byte for byte the same are one source; if their files differ, the registrations they serve are in conflict (decision 11). Each registration's governance is one of: `none` (no set covers it: no agents); `governed` (one source covers it); `conflict` (two or more sources cover it: every agent pauses for it, with the sources named, while other registrations carry on); `unreadable` (its own set could not be read; it covers nothing it can be sure of). When any registration of the data directory is `unreadable`, every other registration's governance is also marked incomplete, naming the unreadable ones, and Cycle 06 pauses agents for it (decision 9). A `serves` URL that matches no registered repository is reported and invalidates nothing. The registered repositories are those of one data directory: the one in use for the reads, the factory's `data/` for `factory approve` and the dispatcher.

K-7. **URLs.** `serves` takes `ssh://[user@]host[:port]/path` and `[user@]host:path`. Normalisation drops the user, lowercases the host, drops port 22, trims slashes and one trailing `.git`, and keeps the path's case; `ssh://git@Host:22/org/repo.git/` and `git@host:org/repo` are equal. Any other form in `serves` is a problem. A registered repository's URL is its publication remote's fetch URL, normalised; one without a publication remote, with a remote the clone lacks, or whose URL does not parse, has none and is governed only by its own set.

K-8. **The write commands.** `agent add`, `agent save`, `queue add` and `queue save` take `--repo` (the registered root), a JSON `--input` and `--request-id`. They are unconfirmed: `--prepare` answers `not_confirmable`. Each commits exactly one file to the root's primary branch and publishes nothing (`repo sync` does). Uncommitted changes to other paths neither block the write nor enter its commit. Publication off does not refuse these commands, since they publish nothing. The answers:

| Condition | Code | Record |
| --- | --- | --- |
| A setup is pending | `setup_pending` (exit 3) | none |
| The input is malformed (a missing or unknown member, a wrong type) | `invalid_input` (exit 2) | none |
| The committed configuration at HEAD is in pull-request mode | `pull_request_mode` (exit 3) | none |
| The root is not a registered repository, or cannot be opened | `repository_not_registered`, `repository_inaccessible` | none |
| Another operation holds the repository | `busy` (exit 5), or `recovery_required` (exit 3) naming a stopped one | none |
| The configuration is invalid | `invalid_configuration` (exit 3) | kept |
| The configuration turned to pull-request mode since the request was accepted | `pull_request_mode` (exit 3) | kept |
| The primary is not checked out | `wrong_branch` (exit 3) | kept |
| The file the write touches differs between HEAD, the Git index and the working tree | `worktree_not_clean` (exit 3) | kept |
| `agent add` of a name whose file exists with other content; `queue add` of a name the workflow has with another owner | `occupied_path` (exit 2) | kept |
| `agent save` of an absent agent; `queue add` or `queue save` with no `workflow.toml`; `queue save` of an absent queue | `path_not_found` (exit 2) | kept |
| `agent save` over an agent file whose front matter does not parse; `queue add` or `queue save` over a `workflow.toml` that does not parse or writes its queues other than as `[[queue]]` tables | `invalid_input` (exit 2) | kept |
| The file the write produces has a problem the base file did not have | `invalid_input` (exit 2) | kept |
| `agent save` whose `observation` no longer matches the file | `external_change` (exit 3) | kept |
| No commit identity | `identity_required` (exit 3) | kept |
| A write that changes nothing | `already_applied` | kept |
| The same request again | the stored answer, byte for byte | — |

A write that stops after its file is written is a stopped operation of the repository, as a stopped `remote select` is: other writes answer `recovery_required` naming it; the same request, or `operation resume`, finishes it; `operation abandon` ends it and reports the file it may have left changed.

K-9. **Write inputs.** `agent add`: `name`, `harness`, `take` and `body` required; `model` and `may_set` optional. `agent save`: `name` and `observation` (from `agent show`) required; `harness`, `model`, `may_set`, `take` and `body` optional, `null` clearing `model` or `may_set`. `queue add` and `queue save`: `name` and `owner`. In the JSON input, `take` is a list of closed objects whose members are the conditions of K-4, all optional, and a `metadata` condition is a list of `{key, value}` objects (design R-32). `queue add` and `queue save` change only that queue's `[[queue]]` table and keep the rest of `workflow.toml` as it was, comments and layout included; a new queue's table follows the last existing one. An agent file is written whole in a fixed key order, so comments in its front matter do not survive a save.

K-10. **Approval by write** (decisions 1 and 2). After its commit, a write records approval of the file it wrote when a factory directory exists, the repository has a URL (K-7), and the base file it replaced was absent or present with an approval whose digest equals the base's. A base present with no approval, or with another approved digest, records nothing. The answer's `data.approval` is `recorded`, `waiting` (the base was not the approved version), `unrecorded` (the store could not be written; the commit stands) or `not_applicable` (no factory directory, or no URL); it is null for `already_applied`, which records nothing. A request re-entered after an interruption between its commit and its answer reads the store: `recorded` when the store holds the written digest for that file, `unrecorded` otherwise.

K-11. **The agent reads.** `agent list --repo`, `agent show --repo --name` and `agent check --repo` read the set at the root's local primary ref (decision 3), and need neither the primary checked out nor a clean working tree, and refuse in no mode (decision 10). Each file carries its `digest` and `published`: true when its blob at the local tip equals its blob at the published primary (`refs/remotes/<publication remote>/<primary>`), false when it differs or is absent there, null when there is no published primary (no publication remote, publication off, or a remote never fetched). `agent list` gives the workflow's summary, each agent's summary and problems, and the repository's governance in the data directory in use. `agent show` gives one agent's parsed definition, its body and an `observation` for `agent save`. `agent check` gives every problem of the set and the repository's governance, and always answers `ok`: whether the set is valid is in its data. Human output escapes every printed field, a prompt's body included, as every other printed field is escaped.

K-12. **The queue reads.** `queue list` and `queue show --name` take no `--repo` and read every repository registered in the data directory in use. `queue list` gives each queue named by a governing workflow or by an open ticket; for each repository, the owners the workflows covering it give the queue (one when it is governed, several in a conflict, none when no covering workflow declares it, which marks the queue undeclared there) and its count of open tickets. `queue show` gives the queue's open tickets from every repository in ready order, priority then oldest first (RFC decision 21), with their repository, status, readiness, priority, assignee and worker. A repository that cannot be read is listed with its failure code, and the others are still given.

K-13. **The store.** The factory directory is `MANYHANDS_FACTORY_DIR` (read by the CLI only, as `MANYHANDS_DATA_DIR` is), or `manyhands-factory` in the platform's local data directory (`~/.local/share/manyhands-factory` on Linux). The store is its `store.sqlite3`, created with mode 0600 at its first approval. It keeps, per source URL and file path, one approved version (decision 1): the digest (lowercase hexadecimal BLAKE3 of the file's bytes), the content, the time and whether a write or `factory approve` recorded it. A file present at a tip waits when its digest differs from its approved digest or it has none; an absent file never waits. A factory directory without a store holds no approvals.

K-14. **`factory approve`.** It takes no `--repo` and is unconfirmed: the digest binds the approval to the content the listing showed (decision 8). It reads the repositories registered in the factory directory's `data/`, each at its published primary as last fetched; one without a published primary is listed as unread. Without `--digest` it lists every waiting file with its source URL, path, digest, approved digest (or null) and a unified diff from the approved content (from empty for a new file), and answers `ok`, also when nothing waits or there is no factory directory; it creates nothing. `factory approve --digest <d>` approves every waiting file whose content has that digest and lists them; a digest that every such file already has approved answers `already_applied`; one no file at a tip has answers `invalid_input`; with no factory directory it answers `path_not_found`. It keeps no request record. Approving is the person's: the skills hand it to them, and a test pins that rule (design D-6, E-15). Human output escapes the diff as every other printed field.

K-15. **`pull_request_mode`** is a new result code: blocked, exit 3, "This repository works by pull requests; the command needs a direct repository."

K-16. **Platforms.** Every command of this Cycle works on every platform Manyhands supports (PRD `MH-TRUST-003`).

## Acceptance And Exit Evidence

| ID | Requirement | Proof (planned; nothing run yet) |
| --- | --- | --- |
| A1 | K-1, K-2: files and workflow validation | Library table tests, one row per rule: each key's form, unknown keys, several faults in one file, no approval status, `close` on a reserved status and on two statuses, duplicate queues, a non-regular blob, a non-UTF-8 or oversize file |
| A2 | K-3 to K-5: agents, `take` and prompts | Library table tests: name rules, each condition and its refusals (empty lists, a scalar for a list, `blocked`, `assignee` with `no_assignee`, an owned metadata key, an unknown condition, `changed_since` naming no agent), unknown keys, placeholders and escapes, and an alternative's `TicketFilter` |
| A3 | K-6, K-7: URLs, sets and governance | Library table tests: both URL forms and their variants; own, hub, two hubs, own and hub, an invalid hub, a pull-request hub, an unmatched URL, a registration without a URL, two clones of a served repository, two clones of a hub with the same and with different files (decision 11), an unreadable registration and the others marked incomplete (decision 9); and a registration's URL from its configuration and remote |
| A4 | K-13: the store and waiting | Library tests with a temporary factory directory: a changed digest waits until approved; a revert to an older approved version waits (decision 1); an absent file never waits; a directory without a store; the store's mode |
| A5 | K-8, K-9: the writes | Library tests of the write step (one commit of one path, other changes left alone, every refusal, a failed commit, resume and abandon after each step); `cli` target: each write through the binary, `pull_request_mode`, publication off not refusing, no identity, a hand-written comment kept by `queue add`; replay and `request_mismatch` in the shared conformance table |
| A6 | K-10: approval by write | Library table: `recorded` for an absent and an approved base, `waiting` for a base with no approval and for one with another approval (decision 2), `not_applicable`, `unrecorded`, null for `already_applied`, and both answers of a re-entered request; `cli` target: a write approves what it wrote, and a write over a hand commit answers `waiting` |
| A7 | K-11, K-12: the reads | `cli` target: `agent list`, `show` and `check` with `published` true, false (changed and absent) and null (no remote, publication off, never fetched), in a pull-request repository and with the root on another branch (decision 10); a body holding an escape sequence printed escaped; `queue list` and `queue show` over two registered repositories in ready order, with an undeclared queue, a conflict's owners and an unreadable repository; the reads change nothing |
| A8 | K-14: `factory approve` | `cli` target with `MANYHANDS_FACTORY_DIR` set: the listing with a diff, a diff holding an escape sequence, approval by digest, `already_applied`, `invalid_input`, `path_not_found`, nothing created without a factory directory |
| A9 | Scope item 7 | Library test of the queue-names read; Cycle 02's suggestion test extended if Cycle 02 merged first |
| A10 | K-15, scope item 8: contracts | The catalog, schema, golden and code-table tests updated by the named edits (design E-1 to E-25) and green; the amended documents |
| A11 | AGENTS.md gates; K-16 | Static gates, the fast tier and the SSH targets AGENTS.md's table selects (`mutation_remote`, since `src/repository/mutation/` changes), once at review-ready; K-16 on macOS and Windows by the native Build after merge, with the owner's dispatch |

## Product-Owner Decisions

1. **One approved version per file** (2026-12-05). Only the latest version the operator approved or wrote runs. A collaborator's revert to an older version waits for approval again. Cost: between an `agent` or `queue` write and its publication, a running dispatcher sees the older published version as waiting and pauses the agents it affects until `repo sync`.
2. **A write over a waiting file approves nothing** (2026-12-05). When the file an `agent save`, `queue add` or `queue save` replaces is not the approved version, the write commits and says the file still waits; `factory approve` then shows the diff from the approved version, the pulled change and the write together.
3. **The agent reads use the local primary, marked published** (2026-12-05). `agent list`, `agent show` and `agent check` read the root's local primary, so what a write committed shows at once, and each file says whether it matches the published primary, which is what the dispatcher runs.
4. **Unknown keys make a definition file invalid** (2026-12-05), so a misspelled restriction cannot be dropped silently. A definition written for a newer Manyhands is invalid on an older one.
5. **A new code, `pull_request_mode`** (2026-12-05), for the writes in a pull-request repository, rather than `invalid_configuration`, whose message would be wrong.
6. **Workflow keys other than queues are edited by hand** (2026-12-05), as the RFC says. `queue add` refuses when there is no `workflow.toml`.
7. **One Cycle** (2026-12-05), as filed.
8. **`factory approve` approves by digest, unconfirmed** (2026-12-05). The listing shows each diff and `--digest` approves exactly that content; it keeps no request record, and a test pins it to the skills' "hand to the person" column, as `request cancel` is pinned. Rejected: a confirmed command like `host approve`, with a fifth command of the mutation boundary.
9. **An unreadable registration marks the rest incomplete** (2026-12-05). A registration whose definitions cannot be read is `unreadable`, and every other registration of the data directory is marked incomplete, naming it; Cycle 06 pauses agents for incomplete governance. Cost: one broken clone pauses the factory until it is fixed or unregistered. Rejected: Cycle 06 remembering the last coverage, and falling back to each repository's own set.
10. **The agent reads check neither the checkout nor the mode** (2026-12-05). They read refs, so they work with the root on another branch, with a dirty tree and in a pull-request repository. A departure from the RFC's "Definitions" bullet, recorded above.
11. **Two clones of one hub are one source when their files are identical** (2026-12-05), and the repositories they serve are in conflict when the files differ. Rejected: always a conflict, and always one source.

## Known Limits

- Comments in an agent file's front matter do not survive `agent save` (K-9). `workflow.toml` keeps its comments and layout, a trailing comment on a changed `owner` line included.
- A repository without a publication remote URL can record no approval (K-10, K-13). The factory serves only repositories it clones by URL, so this costs nothing until a factory serves such a repository, which none can.
- Before Cycle 06's `factory setup`, the factory directory exists only if a person makes it, so no approval is recorded by a write (`not_applicable`) and `factory approve` finds nothing.
- An approval made in one data directory's clone applies to every clone of the same URL on the machine: approval is per source URL and file, not per clone.
- A digest names content, so `factory approve --digest` approves every waiting file with that content, in every source.
- One unreadable registration pauses the factory's other repositories (decision 9).

## Open Questions

None. The owner answered eleven on 2026-12-05 (decisions 1 to 11).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | What a write approves when the file it replaces waits | decision | Decision 2 | RFC "Definitions", last bullet |
| Planning research | How many approved versions a file keeps | decision | Decision 1 | RFC decision 10 |
| Planning research | Which tip the reads use, and what "published" means for a local-only registration | decision | Decision 3; K-11 | RFC "Definitions"; Cycle 03 |
| Planning research | Unknown keys in definitions | decision | Decision 4 | Ticket acceptance: "unknown keys" |
| Planning research | No code for the refusal in a pull-request repository | decision | Decision 5 | No existing verb refuses on the mode (design F-9) |
| Planning research | No command for the workflow's keys other than queues | decision | Decision 6 | RFC command table |
| Planning research | Size | decision | Decision 7 | Plan |
| Planning research | `serves` per agent (PRD) or per set (RFC) | settled | RFC decision 9; departure recorded; PRD amendment note | PRD `MH-AGENT-001`, RFC decision 9 |
| Planning research | Cycle 02's ticket gives this Cycle the desktop's definition queues | ruling | Scope item 7, design R-17 | vh-s86v0's ticket; the peer session's agreement |
| Planning research | Store schema, key, digest and the factory directory's default | ruling | Design R-11 to R-14 | RFC "Left to planning" |
| Review of revision 1, source and feasibility | 1 Blocking (the configuration clean check is not strict and has three callers), 8 Important (identity source, the new operation's published enumerations and total matches, `DATA_ROOTS` holding read roots, dead code between tasks, when `invalid_input` keeps a record, TOML errors naming no key, the audit's code unions, open objects), 12 Minor, 4 suspected | settled and ruling | All applied (design R-20, R-21, R-32 to R-38; E-10, E-14, E-19 to E-25; plan Tasks 5 to 7) | Findings checked against the source |
| Review of revision 1, contract and consistency | 2 Blocking (the reads' checks against the RFC; open `take` objects in the input schema), 20 Important, 10 Minor, 6 owner questions | decision, settled and ruling | Decisions 8 to 11; `close` on one status settled from the RFC's approval check; the rest applied | Findings checked against their authorities |
