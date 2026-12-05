---
id: 01M945PFB20KABZHQ30V1YM6B1
title: 'Wave 07 Cycle 04: Factory Definitions'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 04: Factory Definitions

Ticket: vh-r0fxr (`01M91AM397WJBTKNPQ4TMS3ZZ5`), branch `manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 04 design](../plans/2026-12-05-wave-07-cycle-04-factory-definitions-design.md). Plan: [Cycle 04 implementation plan](../plans/2026-12-05-wave-07-cycle-04-factory-definitions-implementation.md).

Status: **draft**, revision 1, not yet independently reviewed.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 7.

## Purpose And Authority

This is the fourth Cycle of Wave 07. A repository opts into the factory by committing `.manyhands/factory/`: one `workflow.toml` and one `agents/<name>.md` per agent. This Cycle parses and validates those files, works out which definition set governs each registered repository (its own, a hub's, or a conflict between two), and gives people commands to add and change agents and queues, to read definitions and queues, and to approve definitions on their machine. Nothing runs an agent yet: the dispatcher is Cycle 06's. What this Cycle builds is what the dispatcher and the guard read: the parsed workflow and agents, the governance of each repository, and which definition files wait for the operator's approval.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`: decisions 9, 10 and 16; sections "Definitions", "The factory directory" (the store's approvals), "Safety rails, notices and operating commands" (the command table), "Registry and index" (the store is its own file) and "Testing".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.2, approved 2026-12-04: `MH-WORKFLOW-001`, `MH-AGENT-001`, `MH-AGENT-002`, `MH-AGENT-003`, `MH-FIELD-005`, `MH-OPS-001` (viewing a queue, listing agents, approving a waiting definition) and `MH-TRUST-003` (these commands work on every platform).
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
| Running beside it | vh-s86v0 (Cycle 02, the desktop's fields), planned in another session. Its files are `src/desktop/` and `src/drafts/`. Its ticket gives the desktop's queue suggestions a second source, the repository's definitions, and gives the wiring to whichever of the two Cycles lands second (scope item 7). Both sessions message each other before any Cargo command and before editing the Wave 07 document. |
| Dependents | vh-j4qek (Cycle 05, the guard and the approval check) reads the workflow's approval status, reserved statuses and fields, and `may_set`; vh-eqzn3 (Cycle 06, the dispatcher) evaluates `take`, fills prompts, reads governance and approval state, and extends the store; vh-pv168 (Cycle 08) writes this project's definitions and the `manyhands-factory` skill |
| Overlapping open tickets | none found that edit `.manyhands/factory/`, the catalog's new resources or a factory store |
| Deployments | none: no repository has `.manyhands/factory/` before this Cycle |

## Scope

1. **Definitions** (design Part A): `workflow.toml` and `agents/<name>.md` parsed from Git objects at a branch tip and validated, with a problem per fault; an agent's `take` alternatives built as Cycle 01's `TicketFilter` values plus the two factory conditions, parsed and validated here and evaluated by Cycle 06; prompt templates and their placeholders.
2. **Definition sets and governance** (Part B): the URL normalisation of `serves`, a set's coverage of registered repositories, and each repository's governance: none, one set, or a conflict.
3. **The store and approval** (Part C): `store.sqlite3` in the factory directory, one approved version per definition file (decision 1), which files wait at a tip, and the diff from the approved version.
4. **Writes** (Part D): `agent add`, `agent save`, `queue add` and `queue save` commit one file to the registered root's primary and do not publish; they refuse in a pull-request repository with a new code, `pull_request_mode` (decision 5); a write records approval of what it wrote only when the file it replaced was approved (decision 2).
5. **Reads** (Part E): `agent list`, `agent show` and `agent check` read the root's local primary and mark each file published or not (decision 3); `queue list` and `queue show` read every repository registered in the data directory in use.
6. **`factory approve`** (Part F): lists the definition files waiting in the factory's own data directory, each with a diff, and approves one by digest.
7. **The desktop's queue suggestions** (Part E): a library read of the queue names a repository's governing workflow declares. If Cycle 02 has merged before this Cycle's review-ready gate, this Cycle also adds that read to Cycle 02's suggestion function; otherwise Cycle 02 does (its ticket's rule).
8. The amendments to the CLI contract, the canonical content schema, the Implementation Queues RFC and PRD, the API audit and the skills (design D-1 to D-6).

## Explicit Exclusions And Downstream Obligations

- **Running agents** is Cycle 06's (vh-eqzn3): choosing work, evaluating `take` (including `person_commented_since` and `changed_since`), filling prompts with real values, pausing agents for a conflict, an invalid set or a waiting approval, and telling the operator. This Cycle gives it the parsed definitions, the governance and the waiting state as library calls (design Part G).
- **The factory directory's creation**, `factory.toml`, `factory setup` and the rest of the store (runs, ticket state, published commits, first-seen order, control requests) are Cycle 06's. This Cycle never creates the factory directory; it creates `store.sqlite3` inside one that exists, with only the approvals table and a migrations table that Cycle 06 extends.
- **The guard and the approval check** are Cycle 05's (vh-j4qek). They read the workflow types defined here.
- **This project's own definitions** and the `manyhands-factory` skill are Cycle 08's (vh-pv168).
- **Workflow keys other than queues** (statuses, the approval status, reserved statuses and fields, actions, `serves`) have no command: they are edited by hand and committed, and wait for `factory approve` like a pulled change (decision 6).
- **Removing** an agent or a queue has no command: it is a hand edit. A removed file waits for nothing, since an absent definition runs nothing.
- **Approval state in the reads**: `agent list`, `agent show` and `agent check` do not show whether a file is approved; `factory approve` does.

## Departures From The RFC And The Ticket

- **`serves` is per set, not per agent.** PRD `MH-AGENT-001` has an agent definition name "any other repositories it serves", and `MH-AGENT-003` pauses one agent name when two definitions of it cover a repository. RFC decision 9 states `serves` once, in the workflow, and the RFC pauses every agent of a repository that two sets cover. This Cycle follows the RFC. Since a set without a workflow is invalid (K-5), "covered by two sets" is "covered by two workflows", the PRD's second case. The PRD gains an amendment note (design D-4).
- **What a write approves** (decision 2). The RFC says "`agent` and `queue` commands record approval of what they wrote". A write records it only when the file it replaced was the approved version, or was absent; otherwise the file still waits, so that a write never approves a pulled change nobody reviewed.
- **Which tip the reads use** (decision 3). The RFC reads definitions "from the tip of the primary branch as last fetched into the dispatcher's clone". The dispatcher and `factory approve` do. The `agent` reads read the root's local primary, which the `agent` and `queue` writes commit to, and say for each file whether it matches the published primary.
- **The refusal in a pull-request repository** gets a new code, `pull_request_mode` (decision 5); the RFC names none.
- **`readiness` in `take`** takes only `ready`. The RFC lists readiness among the conditions, but also says the dispatcher never takes a blocked ticket, so `blocked` could never match (design R-9).
- **The desktop's queue suggestions** are not in this Cycle's ticket. Cycle 02's ticket gives them to whichever Cycle lands second (scope item 7).

## Required Contract

K-1. **Files.** Definitions are `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/<name>.md`, read from Git objects at a branch tip, never from the working tree. Only a regular blob (mode `100644`), valid UTF-8, at most 256 KiB, is read; anything else at those paths is a problem and the file is invalid. Another path under `.manyhands/factory/` is reported (`unexpected_path`) and invalidates nothing. A repository with nothing under `.manyhands/factory/` at the tip has no definitions and behaves as before (PRD `MH-FACTORY-001`).

K-2. **The workflow.** `statuses` (required, a non-empty list of distinct statuses), `approval` (required, one of `statuses`), `reserved_statuses` and `reserved_fields` (optional, non-empty lists when present; statuses from `statuses`, fields as front-matter keys), `serves` (optional, a non-empty list of SSH URLs), `[[queue]]` tables with `name` (Cycle 01's queue rule, unique in the workflow) and `owner` (Cycle 01's identity rule), and `[actions]` mapping a status from `statuses` to `close` or `notify`. The reserved statuses are the approval status and `reserved_statuses`; the reserved fields are `queue`, `assignee`, `worker`, `worker_since` and `reserved_fields`. `close` attached to a reserved status is a problem. An unknown key anywhere is a problem (decision 4). A workflow with any problem is invalid, and its set's agents do not run.

K-3. **Agents.** The name is the file stem: a lowercase letter, then lowercase letters, digits and hyphens, at most 64 characters. Front matter is YAML between `---` lines starting at byte zero, as an item's is; the body after it is the prompt and must not be blank. Keys: `harness` (required, a name of the same form), `model` (optional text), `may_set` (optional, a non-empty list of statuses from the workflow, none reserved) and `take` (required, a non-empty list of alternatives). An unknown key is a problem (decision 4), `manyhands_managed` included. An agent with any problem is invalid and does not run.

K-4. **`take`.** Each alternative is a non-empty mapping. A ticket matches an agent when it matches any alternative, and an alternative when every condition in it holds. Conditions: `queue`, `status`, `type`, `project`, `team` and `assignee`, each a non-empty list meaning "any of"; `no_assignee: true`, not with `assignee`; `priority`, a non-empty list of integers from 0 to 2147483647; `readiness: ready`; `metadata`, a non-empty mapping of a custom front-matter key to a text value, keys Manyhands owns refused; `person_commented_since: true`; `changed_since: <agent>`, naming an agent of the same set. Statuses must be in the workflow's `statuses`, queues and identities must pass Cycle 01's rules. Each alternative is available to Cycle 06 as a `TicketFilter` with readiness `Ready` plus its factory conditions; whatever `take` says, the dispatcher never takes a ticket in no queue, blocked, closed or closing (Cycle 06).

K-5. **Prompts.** The placeholders are `{ticket}`, `{slug}`, `{title}`, `{repo}`, `{worktree}`, `{agent}` and `{worker}`; `{{` and `}}` are literal braces; any other brace is a problem. The library fills a template from given values (Cycle 06 supplies them).

K-6. **Definition sets and governance.** A set is one repository's `.manyhands/factory/` at the tip read; it exists when that tip holds a `workflow.toml` or any agent file, and one with agents and no workflow is invalid. A set covers its own registration, and every registered repository whose publication remote URL equals one in its `serves` after normalisation (K-7). A set whose workflow parses covers by its `serves` even when it is invalid, so a broken hub pauses its repositories rather than leaving them to another set. A repository covered by no set has no agents; by one set, is governed by it; by two or more, is in conflict, and every agent pauses for it, with the sets named, while other repositories carry on. A `serves` URL that matches no registered repository is reported and invalidates nothing. The registered repositories are those of one data directory: the one in use for the reads, the factory's `data/` for `factory approve` and the dispatcher.

K-7. **URLs.** `serves` takes `ssh://[user@]host[:port]/path` and `[user@]host:path`. Normalisation drops the user, lowercases the host, drops port 22, trims slashes and one trailing `.git`, and keeps the path's case; `ssh://git@Host:22/org/repo.git/` and `git@host:org/repo` are equal. Any other form in `serves` is a problem. A registered repository's URL is its publication remote's fetch URL, normalised; one without a publication remote, or whose URL does not parse, has none and is governed only by its own set.

K-8. **The write commands.** `agent add`, `agent save`, `queue add` and `queue save` take `--repo` (the registered root), a JSON `--input` and `--request-id`, and run alone: `--prepare` answers `not_confirmable`. Each commits exactly one file to the root's primary branch and publishes nothing (`repo sync` does). The first three rows are answered before the request is accepted and keep no record; the order of the rest is design Part D's.

| Condition | Code |
| --- | --- |
| A setup is pending | `setup_pending` (exit 3), no record kept |
| The committed configuration is in pull-request mode | `pull_request_mode` (exit 3), no record kept |
| The input is malformed, or the file it would produce has a problem of its own | `invalid_input` (exit 2), nothing written |
| The configuration is invalid | `invalid_configuration` (exit 3) |
| The primary is not checked out | `wrong_branch` (exit 3) |
| The file the write touches differs between HEAD, the Git index and the working tree | `worktree_not_clean` (exit 3) |
| `agent add` of a name whose file exists with other content; `queue add` of a name the workflow has with another owner | `occupied_path` (exit 2) |
| `agent save` of an absent agent; `queue add` or `queue save` with no `workflow.toml`; `queue save` of an absent queue | `path_not_found` (exit 2) |
| `agent save` whose `observation` no longer matches the file | `external_change` (exit 3) |
| No commit identity | `identity_required` (exit 3) |
| The same request again | the stored answer, byte for byte |
| A write that changes nothing | `already_applied` |

Uncommitted changes to other paths neither block the write nor enter its commit. Publication off does not refuse these commands, since they publish nothing.

K-9. **Write inputs.** `agent add`: `name`, `harness`, `take` and `body` required; `model` and `may_set` optional. `agent save`: `name` and `observation` (from `agent show`) required; `harness`, `model`, `may_set`, `take` and `body` optional, `null` clearing `model` or `may_set`. `queue add`: `name` and `owner`. `queue save`: `name` and `owner`. `queue add` and `queue save` change only that queue's table and keep the rest of `workflow.toml` as it was, comments and layout included. An agent file is written whole in a fixed key order, so comments in its front matter do not survive a save.

K-10. **Approval by write** (decisions 1 and 2). After its commit, a write records approval of the file it wrote when a factory directory exists, the repository has a URL (K-7), and the file it replaced was absent or had the approved digest. Otherwise it records nothing. The answer's `data.approval` is `recorded`, `waiting` (the replaced file was not the approved version), `unrecorded` (the store could not be written; the commit stands) or `not_applicable` (no factory directory, or no URL). A request re-entered after an interruption between its commit and its approval answers `unrecorded`.

K-11. **The agent reads.** `agent list --repo`, `agent show --repo --name` and `agent check --repo` read the set at the root's local primary tip (decision 3). Each file carries its `digest` and `published`: true when its blob at the local tip equals its blob at the published primary (`refs/remotes/<publication remote>/<primary>`), false when it differs or is absent there, null when there is no published primary (no publication remote, publication off, or a remote never fetched). `agent list` gives the workflow's summary, each agent's summary and problems, and the repository's governance in the data directory in use. `agent show` gives one agent's parsed definition, its body and an `observation` for `agent save`. `agent check` gives every problem of the set and of the repository's governance, and always answers `ok`: whether the set is valid is in its data.

K-12. **The queue reads.** `queue list` and `queue show --name` take no `--repo` and read every repository registered in the data directory in use. `queue list` gives each queue named by a governing workflow or by an open ticket, with each repository's owner (from the workflow that governs it) and count of open tickets; a queue on tickets that no governing workflow declares is listed as undeclared. `queue show` gives the queue's open tickets from every repository in ready order, priority then oldest first (Cycle 01's decision 21), with their repository, status, readiness, priority, assignee and worker. A repository that cannot be read is listed with its failure code, and the others are still given.

K-13. **The store.** The factory directory is `MANYHANDS_FACTORY_DIR` (read by the CLI only, as `MANYHANDS_DATA_DIR` is), or `manyhands-factory` in the platform's local data directory (`~/.local/share/manyhands-factory` on Linux). The store is its `store.sqlite3`, created with mode 0600 at its first approval. It keeps, per source URL and file path, one approved version (decision 1): the digest (lowercase hexadecimal BLAKE3 of the file's bytes), the content, the time and whether a write or `factory approve` recorded it. A file present at a tip waits when its digest differs from its approved digest or it has none; an absent file never waits.

K-14. **`factory approve`.** It takes no `--repo`. It reads the repositories registered in the factory directory's `data/`, each at its published primary as last fetched; one without a published primary is listed as unread. Without `--digest` it lists every waiting file with its source URL, path, digest, approved digest (or null) and a unified diff from the approved content (from empty for a new file), and answers `ok`, also when nothing waits or there is no factory directory. `factory approve --digest <d>` approves every waiting file whose content has that digest and lists them; a digest that every such file already has answers `already_applied`; one no file at a tip has answers `invalid_input`; with no factory directory it answers `path_not_found`. It keeps no request record. Approving is the person's: the skills hand it to them (design D-6).

K-15. **`pull_request_mode`** is a new result code: blocked, exit 3, "This repository works by pull requests; the command needs a direct repository."

K-16. **Platforms.** Every command of this Cycle works on every platform Manyhands supports (PRD `MH-TRUST-003`).

## Acceptance And Exit Evidence

| ID | Requirement | Proof (planned; nothing run yet) |
| --- | --- | --- |
| A1 | K-1, K-2: workflow parsing and validation | Library table test, one row per rule: each key's form, unknown keys, no approval status, `close` on a reserved status, duplicate queues, a non-regular blob, a non-UTF-8 or oversize file |
| A2 | K-3 to K-5: agents, `take` and prompts | Library table tests: name rules, each condition and its refusals (empty lists, `blocked`, `assignee` with `no_assignee`, an owned metadata key, `changed_since` naming no agent), unknown keys, placeholders and escapes, and an alternative's `TicketFilter` |
| A3 | K-6, K-7: URLs, sets and governance | Library table tests over registrations in a temporary data directory: both URL forms and their variants, own, hub, two hubs, own and hub, an invalid hub, an unmatched URL, a repository without a URL, two clones of one URL |
| A4 | K-13: the store and waiting | Library tests with a temporary factory directory: a changed digest waits until approved; a revert to an older approved version waits (decision 1); an absent file never waits; the store's mode |
| A5 | K-8, K-9: the writes | `cli` target over a local repository: each write commits one file and publishes nothing; each row of K-8's table; other uncommitted paths stay uncommitted; `queue add` keeps a hand-written comment; replay and `request_mismatch` in the shared conformance table |
| A6 | K-10: approval by write | Library tests: `recorded`, `waiting` after a pulled change (decision 2), `not_applicable`, `unrecorded` |
| A7 | K-11, K-12: the reads | `cli` target: `agent list`, `show` and `check` with `published` true, false and null; `queue list` and `queue show` over two registered repositories in ready order, with an undeclared queue and an unreadable repository |
| A8 | K-14: `factory approve` | `cli` target with `MANYHANDS_FACTORY_DIR` set: the listing with a diff, approval by digest, `already_applied`, `invalid_input`, `path_not_found` |
| A9 | Scope item 7 | Library test of the queue-names read; Cycle 02's suggestion test extended if Cycle 02 merged first |
| A10 | K-15, K-16, scope item 8: contracts | The catalog, schema, golden and code-table tests updated by the named edits (design E-1 to E-18) and green; the amended documents |
| A11 | AGENTS.md gates | Static gates, the fast tier and the SSH targets AGENTS.md's table selects (`mutation_remote`, since `src/repository/mutation/` changes), once at review-ready |

## Product-Owner Decisions

1. **One approved version per file** (2026-12-05). Only the latest version the operator approved or wrote runs. A collaborator's revert to an older version waits for approval again. Cost: between an `agent` or `queue` write and its publication, a running dispatcher sees the older published version as waiting and pauses the agents it affects until `repo sync`.
2. **A write over a waiting file approves nothing** (2026-12-05). When the file an `agent save`, `queue add` or `queue save` replaces is not the approved version, the write commits and says the file still waits; `factory approve` then shows the diff from the approved version, the pulled change and the write together.
3. **The agent reads use the local primary, marked published** (2026-12-05). `agent list`, `agent show` and `agent check` read the root's local primary, so what a write committed shows at once, and each file says whether it matches the published primary, which is what the dispatcher runs.
4. **Unknown keys make a definition file invalid** (2026-12-05), so a misspelled restriction cannot be dropped silently. A definition written for a newer Manyhands is invalid on an older one.
5. **A new code, `pull_request_mode`** (2026-12-05), for the writes in a pull-request repository, rather than `invalid_configuration`, whose message would be wrong.
6. **Workflow keys other than queues are edited by hand** (2026-12-05), as the RFC says. `queue add` refuses when there is no `workflow.toml`.
7. **One Cycle** (2026-12-05), as filed.

## Known Limits

- Comments in an agent file's front matter do not survive `agent save` (K-9). `workflow.toml` keeps its comments and layout.
- A repository without a publication remote URL can record no approval (K-10, K-13). The factory serves only repositories it clones by URL, so this costs nothing until a factory serves such a repository, which none can.
- Before Cycle 06's `factory setup`, the factory directory exists only if a person makes it, so no approval is recorded by a write (`not_applicable`) and `factory approve` finds nothing.
- An approval made in one data directory's clone applies to every clone of the same URL on the machine: approval is per source URL and file, not per clone.
- A digest names content, so `factory approve --digest` approves every waiting file with that content, in every source.

## Open Questions

None. The owner answered seven on 2026-12-05 (decisions 1 to 7).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | What a write approves when the file it replaces waits | decision | Decision 2 | RFC "Definitions", last bullet |
| Planning research | How many approved versions a file keeps | decision | Decision 1 | RFC decision 10 |
| Planning research | Which tip the reads use, and what "published" means for a local-only registration | decision | Decision 3; K-11 | RFC "Definitions"; Cycle 03 |
| Planning research | Unknown keys in definitions | decision | Decision 4 | Ticket acceptance: "unknown keys" |
| Planning research | No code for the refusal in a pull-request repository | decision | Decision 5 | No existing verb refuses on the mode (design F-9) |
| Planning research | No command for the workflow's keys other than queues | decision | Decision 6 | RFC command table |
| Planning research | Size: about 12 tasks | decision | Decision 7 | Plan |
| Planning research | `serves` per agent (PRD) or per set (RFC) | settled | RFC decision 9; departure recorded; PRD amendment note | PRD `MH-AGENT-001`, RFC decision 9 |
| Planning research | Cycle 02's ticket gives this Cycle the desktop's definition queues | ruling | Scope item 7, design R-17 | vh-s86v0's ticket; the peer session's agreement |
| Planning research | Store schema, key, digest and the factory directory's default | ruling | Design R-11 to R-14 | RFC "Left to planning" |
