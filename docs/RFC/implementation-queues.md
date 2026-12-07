---
id: 01M9151B5T59VSZP472PDP9VRH
title: Implementation Queues RFC
manyhands_managed: true
manyhands_kind: document
---
# Implementation Queues RFC

## Status and intent

Status: approved by the owner, 2026-12-04, with the owner's answers to its three open questions (decisions 19 to 21). Ticket: vh-z9tge (`01M90YXW8DCBMGR0TRP6K05W6P`). It implements the [Implementation Queues PRD](../PRD/implementation-queues.md), approved 2026-12-04, which rests on the agreed [design](../research/implementation_queues.md). The design's decisions 1 to 15 and the PRD's decisions 1 to 5 bind this RFC and are not repeated here. Decisions 1 to 18 below are this RFC's own, approved by the owner; decisions 19 to 21 are the owner's answers to the draft's open questions.

This RFC adds three ticket fields and a worker record, factory definitions in the repository, a resident dispatcher with its own Manyhands data, workers whose clones are rebuilt in a sandbox for every run, the guard and the approval check, and the commands to run them. A repository without definitions is unchanged.

It amends the [canonical content schema](canonical-content-and-comment-schema.md), the [index RFC](repository-index-persistence-and-refresh.md), the [CLI contract](cli-contract.md), the [ticket relationships RFC](ticket-relationships-and-short-codes.md), the [desktop RFC](desktop-information-architecture-and-editor.md) (with the Wave 03 D3 details-sheet design it points to), the [runtime RFC](application-runtime-and-polling.md), the [authentication RFC](authentication-and-credential-handling.md), the [Git workflow RFC](git-workflow-and-conflict-recovery.md) and the [test strategy](test-and-compatibility-strategy.md) where the sections below say so. The exact wording of those amendments is written at Cycle planning.

## Why

`scripts/ticket-loop` runs one harness over a hand-written list of tickets, in one clone, and has the agent hand-edit Manyhands files. The owner wants a factory that serves several repositories with several agents, decides what to run from ticket fields rather than a list file, keeps every publishing credential out of the agents' reach, and merges nothing a person has not approved. The PRD states the outcomes; this RFC says how Manyhands provides them.

## Today

**Tickets and the index.** A ticket's known keys are `id, title, type, status, project, team, closed_at, closed_by` (`src/canonical.rs:172-184`). Every other key is kept in `unknown` in file order and written back first (`serialize_item`, `:977-1040`). An invalid value of a known key, such as an empty `project`, makes the whole file nonconforming (`optional_item_string`, `:1172-1189`), so the ticket loses its ID and metadata in reads. The relationship keys `slug`, `parent` and `deps` are handled differently: they stay in the front-matter mapping, are read by `ticket_relationships` (`:243-256`), and a bad value is a problem on a ticket that stays readable (`:229-241`). The index table `discovered_items` has a column per known key plus `closed_by`, `slug` and `unknown_metadata`, a JSON object of the other keys (`src/repository/discovery.rs:2629-2643`, `:3101-3106`, `:251-316`). Columns are added by `migrate_item_read_schema`, which marks the index for refresh (`:3192-3227`). Ticket filters (`TicketFilter`, `src/repository/read/items.rs:69-128`) run in Rust over every row: status, type and project by exact match, closure, short code and readiness; there is no team filter. `ticket list`, `ready` and `blocked` sort newest activity first, then by ULID (`items.rs:1452-1458`). `ticket plan` takes nodes in ULID order (`src/repository/read/graph.rs:153-157`, `:685-709`). Comments are `.manyhands/comments/<item-id>/<comment-id>.md` with `created_at` and `created_by` (canonical schema RFC, line 204).

**Free-form fields (vh-4wqvr).** The in-progress ticket vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`, branch tip `7e0a07e0`, final review dispatched) adds an open `metadata` patch to ticket and document create and save and to comment add, and a repeatable `--metadata key[=value]` list filter. It refuses the keys Manyhands owns, listed in `TICKET_KEYS` (`src/canonical/metadata.rs` on that branch). Its examples use `priority` as a free-form key; the owner has asked that session to change them.

**Inputs and the desktop.** CLI input objects are closed (`InputObject::only`, `src/bin/manyhands-cli/input.rs:117-124`). `ticket save` takes `project` and `team` as a string, or null to clear (`authoring.rs:443-530`). The desktop's details sheet edits Title, Type, Status, Project and Team, with suggestions drawn from loaded tickets (`src/desktop/model/edit/fields.rs:39-45`, `:132-205`), and shows other keys read-only under "Other fields". Its ticket list filters by closure, readiness and text only (`src/desktop/model/tickets.rs:76-123`).

**Data directories.** `MANYHANDS_DATA_DIR` (default `~/.local/share/manyhands`) holds one SQLite file with the registry, the index, key registrations and the one selected key, host pins, polling settings, the operation journals, request replay and confirmations (`src/repository.rs:159`, `:9470-9475`, `discovery.rs:2586-2712`). Only the CLI reads the variable; the desktop always uses the default (`src/desktop/mod.rs:68`). Two data directories may register the same clone, but only the lease files in the Git common directory are shared between them; journals, reservations and liveness are not (`src/repository/coordination.rs:140-192`). Repositories are registered by `repo enable`; there is no clone operation.

**Publication.** `.manyhands/config.toml` names the publication remote by its Git short name (`canonical.rs:84-88`). Its URL must be SSH: `file://` and local paths are refused (`transport/endpoint.rs:56-105`). With no remote named in the configuration, `comment add` saves and reports publication `pending` with `no_publication_remote` (`comment_publication.rs:664-674`), and `item sync` and `poll once` answer `publication_remote_required`. With a remote named that the clone lacks, the endpoints are invalid (`endpoint.rs:19-26`): a synchronization reserves the repository's remote row before it finds that out and stops without settling it (`remote/sync.rs:4650-4652`; read from the code, not run). A clone cannot simply leave the remote out, since the committed configuration names it for every clone. `poll once` fetches only from the publication remote, then materializes new item branches and fast-forwards clean ones (`remote/poll.rs`); only library unit tests can replace its fetch (`synthetic_fetch`, `#[cfg(test)]`, `:1618-1632`). Any `refs/remotes/*/manyhands/<kind>/<id>` counts as proof of publication when a context is released (`context_release.rs:186-201`).

**Identity, keys and close.** Saves take the first Git configuration level that holds both `user.name` and `user.email`, the clone's own configuration first (`repository.rs:12985-13023`). `closed_by` must equal the closure checkpoint's author (`closure/checkpoint.rs:696-733`); `closed_by` itself accepts any non-empty text. The selected key is per data directory. A passphrase key is used through ssh-agent when one is loaded, or unlocked once per process and kept for the session (`keys/session.rs:263-340`, as the desktop's worker does); a non-interactive run without either answers `unlock_required`. A close is driven as `prepare` then `execute` with the confirmation, with no terminal (`mutation/confirm.rs:311`, `mutation/execute.rs:47-58`); the preview gives the context's commit (`TicketClosurePreview::context_oid()`), and the expectation digest refuses a context that moved. A close needs, among other checks, the registered root with the primary checked out and clean, a clean context, no pending comment publication, a primary not ahead of the remote and a known history (`closure/mod.rs:40-69`). The confirmation expires after 600 s. `integration = "pull_request"` in the configuration marks a pull-request repository (`canonical.rs:146-148`, `:1456-1486`). The desktop's polling scheduler is GPUI code (`src/desktop/services/scheduler/`); the library's `poll once` is not.

**Git.** Manyhands uses libgit2 and never runs the `git` program in production. libgit2 runs no hooks and no external filters, but honours a repository's `info/grafts`, `shallow` and `objects/info/alternates`. serde_yaml rejects duplicate keys and does not apply `<<` merge keys.

**The script.** `scripts/ticket-loop` (886 lines, 2026-10-24) runs one harness at a time over `tickets.txt` in its own clone. It runs it in bubblewrap with the whole root mounted read-only, a list of credential paths hidden, and only the PID namespace unshared: the network, abstract Unix sockets and anything not on the list stay reachable. The harnesses run as `claude -p ... --permission-mode bypassPermissions`, `codex exec --dangerously-bypass-approvals-and-sandbox` or `opencode run --auto`. It copies the owner's skills, plugins and settings into the harness's home before each run, but only those folders are replaced, so other files a run writes there survive. It reads the agent's last line `ticket <id>: <state>`, counts runs, failures and stalls, detects rate limits from the log's tail, pushes the ticket branch and opens pull requests with `gh`. The agent hand-edits ticket files ("loop mode", `.agents/skills/working-on-a-ticket/SKILL.md:194-222`). It has run one ticket.

## Goals

- Everything the PRD requires, on Linux, for direct repositories.
- The dispatcher publishes, closes and handles conflicts through Manyhands' own operations, not Git or `gh` behind Manyhands' back.
- The dispatcher never acts, outside the sandbox, on anything a worker can write, except two plain files it reads defensively.
- The guard and the approval check are library code with unit tests, independent of any harness.

## Non-goals

The PRD's non-goals, and also:

- Using the operator's own clones or data directory for factory work. The operator must not register the factory's clones in their own data directory.
- A general plugin or scripting system for workflows.

## Anti-goals

- A worker that can publish, or that holds any key, even by accident of configuration.
- A dispatcher that resolves conflicts, rewrites history or force-pushes.
- A check that trusts a commit's author, date or ancestry claims made inside the sandbox.

## Decisions

Proposed by this RFC and approved by the owner on 2026-12-04:

1. **Fields like relationship keys.** `queue`, `priority`, `assignee`, `worker` and `worker_since` stay in the front-matter mapping, as `slug`, `parent` and `deps` do. A bad value is a problem on a ticket that stays readable, never a nonconforming file.
2. **The worker record is two keys,** `worker` (the worker's identity) and `worker_since` (a UTC time like `closed_at`). Only the dispatcher writes them.
3. **Owned keys.** The five keys join the keys Manyhands owns, so vh-4wqvr's `metadata` patch and `--metadata` filter refuse them, and they get their own inputs and flags.
4. **One factory directory** per machine (default `~/.local/share/manyhands-factory`) holds the dispatcher's Manyhands data, its clones, its store, the exchange folders, the workers' folders, the logins, the logs and the local settings.
5. **Local-only registrations.** A registration can have publication off, a new registry setting that is never committed. Its saves and comments are local only and leave nothing pending; synchronizations and polls refuse with a new code, `publication_off`, before reserving anything; close and promote refuse. Workers use it.
6. **A worker's clone and data directory are rebuilt inside the sandbox for every run,** from a pack the dispatcher writes. Its results come back as a pack and a plain-text list of refs, which the dispatcher reads into a quarantine namespace in its own clone (`refs/manyhands-factory/...`, never under `refs/remotes/`) and checks there. Work a run did not commit is lost.
7. **The guard judges a run's net effect** against what the worker was given and the published primary, path by path, and refuses by default under `.manyhands/`.
8. **The approval check compares content:** the ticket's branch must equal the approved commit merged cleanly with the primary it has since taken in, apart from the ticket's fields and comments (PRD decision 1).
9. **The definitions** are `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/<name>.md` (YAML front matter and a prompt body), read from the tip of the published primary branch. `serves` is stated once, in the workflow, for the whole set.
10. **Definition approval by digest,** in the factory's store. A definition written through `agent` or `queue` commands on this machine is approved by that write.
11. **One process.** The dispatcher is one resident process, `manyhands-cli factory run`. Each worker is a task in it that runs sandboxed child processes. It runs Manyhands operations on any one repository one at a time.
12. **Identities.** Workers commit as `<worker> <noreply@manyhands.invalid>` and the dispatcher as `Manyhands Factory <noreply@manyhands.invalid>`. Any author at `manyhands.invalid` is never a person.
13. **"A person's change"** is a commit that reached the dispatcher from the remote, that the dispatcher's store does not record as published by the factory, and whose author is not at `manyhands.invalid`. Wake-up conditions use the order in which the dispatcher first saw changes, never commit or comment dates.
14. **Notices** run a fixed argument list; their values arrive in environment variables and on standard input, cleaned of control characters.
15. **The harness home is rebuilt for every run** from the configured sources; only the harness's credential file is kept, one per harness and shared by its workers.
16. **`merge_ready`** keeps its name.
17. **Documents edited on the ticket's branch are the ticket's work.** PRD `MH-DISPATCH-002`'s "documents" are document items' own branches, which an agent never publishes.
18. **vh-0ry0a** is superseded for factory agents by the workers' own environments and identities, and is closed when the factory ships.

Made by the owner on 2026-12-04, answering the draft's open questions:

19. **A network namespace of its own.** Each sandbox gets a new network namespace with user-mode networking (pasta): full outbound access, but none of the host's loopback services, abstract sockets (X11, D-Bus) or link-local addresses. Rejected: an allow-list of hosts, since every new tool would need an entry, and the host's network, which lets an agent reach the desktop session and any SSH agent socket.
20. **Workers share only the Nix store.** The Nix store, which its daemon keeps immutable, is the only package store workers share. Each worker has its own language package caches, kept between its runs as its build output is, so one run cannot plant code that another worker runs. This amends PRD `MH-WORKER-001` (PRD 0.2).
21. **Ready order: priority, then oldest first, everywhere.** Ready work and the plan's batches sort by priority, then creation order, for people and the factory alike. In a repository without priorities, `ticket ready` changes from newest activity first to oldest first. This amends PRD `MH-FACTORY-001` (PRD 0.2) and the ticket relationships RFC's ordering.

## Approaches considered

How a worker gets its copy of a repository, and how its work reaches the remote, decides most of the design.

- **A. A worker clone with the real publication remote and no key.** Rejected: every comment would try to publish and refuse for want of a key, and the agent could use any credential it found.
- **B. A worker clone without the remote.** Rejected: the committed configuration names the remote, so the clone's endpoints are invalid and a synchronization leaves the remote row reserved (Today, Publication). The design assumed otherwise.
- **C. A persistent local-only worker clone that the dispatcher updates in place.** Rejected after the security review: the dispatcher would act outside the sandbox on a repository and registry the agent controls (its `.git/config`, worktree paths, alternates, grafts and SQLite file), which can turn the dispatcher's writes into code run as the operator.
- **D. Workers rebuilt in the sandbox from packs, results checked in the dispatcher's clone (chosen, decisions 5 and 6).** The only things that cross from a worker to the dispatcher are a pack and a list of refs, and everything is judged in a clone the agent never touches. The cost is a fresh checkout per run; a worker's build output and package caches persist outside the clone.
- **E. Workers writing into the dispatcher's clone through their own worktrees.** Rejected: the sandbox would need write access to the clone the dispatcher publishes from.

## Ticket fields

| Key | Value | Written by |
| --- | --- | --- |
| `queue` | a non-empty string without control characters, at most one | a person |
| `priority` | a YAML integer from 0 to 2147483647, smaller is more urgent | a person, unless the workflow allows agents |
| `assignee` | an identity: a non-empty name, a space, and an address with one `@` in angle brackets | a person |
| `worker` | the worker's identity | the dispatcher only |
| `worker_since` | a UTC time in the form `closed_at` uses | the dispatcher only |

- **Reading.** Each key is read from the mapping as the relationship keys are (decision 1). A wrong type or form is a per-item problem, one code per key (`invalid_queue`, `invalid_priority`, `invalid_assignee`, `invalid_worker`); the ticket stays readable, the field reads as absent, and no agent takes the ticket while the problem stands (PRD `MH-FIELD-005`). A string `priority` such as `"1"` is a problem. `assignee` gets a new, stricter parser than `closed_by`'s.
- **Writing.** `ticket create` and `ticket save` take `queue`, `priority` and `assignee`; on save `null` clears one. They join the request digest only when present, as vh-4wqvr does for `metadata`, so earlier requests still replay. `worker` and `worker_since` are not CLI inputs. The writer keeps each key's place in the file, as relationship keys keep theirs.
- **Index.** Five columns on `discovered_items`, added by the item-read migration, which marks the index for refresh.
- **Filters.** `ticket list`, `ready`, `blocked` and `plan` gain `--queue`, `--assignee`, `--team` and `--priority`, and every field flag becomes repeatable, meaning "any of". `--no-queue` and `--no-assignee` select tickets without one. vh-4wqvr's `--metadata` covers custom fields. Agents' filters use the same library type.
- **Order** (decision 21). Ready work and each batch of the plan sort by priority (tickets without one last), then by ULID, which is creation order, in every repository; this replaces the ticket list ordering that the relationships RFC gives ready work today. `ticket list --order priority` does the same for a list; its default order is unchanged. `critical-path` is unchanged.
- **Reads.** `ticket show`, human and JSON, gives the five fields; the item schema gains them as optional fields.

## Definitions

A repository opts in by committing `.manyhands/factory/`. Definitions are read from the tip of the primary branch as last fetched into the dispatcher's clone, so only what is published on the primary is live (PRD `MH-AGENT-001`), and the dispatcher's poll is the only import step.

```toml
# .manyhands/factory/workflow.toml
serves = ["git@github.com:example/other.git"]   # other repositories, by remote URL
statuses = ["open", "implementing", "waiting", "review_ready", "changes_requested", "review_passed", "merge_approved", "merge_ready"]
approval = "merge_approved"                     # always reserved for a person
reserved_statuses = []
reserved_fields = ["priority"]                  # queue, assignee and the worker record always are

[[queue]]
name = "implementation"
owner = "Owner Name <owner@example.com>"

[actions]
waiting = "notify"
review_passed = "notify"
merge_ready = "close"
```

```markdown
---
harness: claude
model: opus
may_set: [implementing, waiting, review_ready]
take:
  - queue: [implementation]
    status: [open, implementing, changes_requested]
    readiness: ready
  - queue: [implementation]
    status: [waiting]
    readiness: ready
    person_commented_since: true
---
Work on ticket {ticket} in {worktree}. Follow the working-on-a-ticket skill ...
```

- **A definition set** is one repository's `workflow.toml` and its `agents/`. It serves its own repository and the ones its `serves` lists. A repository covered by two sets (its own and a hub's, or two hubs') is a conflict: every agent pauses for that repository and the operator is told; other repositories carry on (PRD `MH-AGENT-003`). URLs are compared after normalising `ssh://user@host/path` and `user@host:path` forms, against the clones registered in the dispatcher's data directory.
- **Agents.** The file name is the agent's name. `take` is a list of alternatives: a ticket matches when it matches any one, and an alternative matches when every condition in it holds. Conditions are the field conditions of Ticket fields (a list means "any of"), `readiness`, and two factory conditions: `person_commented_since: true` (the dispatcher has seen a person's comment on the ticket, decision 13, since this agent's last run on it) and `changed_since: <agent>` (the dispatcher has seen a commit on the ticket's branch, other than one that changes only fields and comments, since that agent's last run on it). Whatever `take` says, the dispatcher never takes a ticket that is in no queue, blocked, closed or closing. `may_set` lists the statuses the agent may move a ticket to, from the status the ticket had when its run began. The body is the prompt template, with `{ticket}`, `{slug}`, `{title}`, `{repo}`, `{worktree}`, `{agent}` and `{worker}`.
- **The workflow.** Exactly one approval status, always reserved (PRD `MH-WORKFLOW-001`). `actions` attaches `close` or `notify` to a status, from that fixed set (design decision 15). A workflow that names no approval status, or attaches `close` to a reserved status, is invalid: its agents do not run and the operator is told.
- **Commands.** `agent add`, `agent save`, `agent list`, `agent show`, `agent check`, `queue add` and `queue save` work on the registered root's primary branch, as `remote select` does: they need it checked out and clean, commit to it and do not publish (`repo sync` does). They refuse in a pull-request repository. `queue list` and `queue show` read the data directory in use, like other reads.
- **Definition approval** (decision 10). The store keeps, per source repository and file, the digest the operator approved. A different digest at the primary's tip pauses the agents that file affects and notifies the operator. `factory approve` lists what waits, with a diff against the approved version, and approves by digest. `agent` and `queue` commands record approval of what they wrote when a factory directory exists on the machine.


Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle document's decisions 1 to 5 and 8 to 15, and its Departures section; the Cycle's design D-3). This section stands except where the list below changes it, and each item says what the code does. The [CLI contract](cli-contract.md) holds the commands' interfaces.

- **Files and problems.** A definition file is read from Git objects at a branch tip, never from the working tree: only a regular blob (mode `100644`), valid UTF-8 and at most 256 KiB is read, and anything else at a definition path is a problem of that file (`not_regular`, `too_large`, `not_utf8`) and makes it invalid. Another path under `.manyhands/factory/` is `unexpected_path`, reported, and invalidates nothing. Every fault in a file is reported, each with its location in the file and a code from one closed enumeration of 28, and a problem of any other code invalidates its file: a workflow with one makes its set invalid and its agents do not run, while an invalid agent is invalid on its own and does not stop the others. An agent's name is its file's stem and matches `^[a-z][a-z0-9-]{0,63}$`, as does a `harness`. A set is a repository's `.manyhands/factory/` at the tip read; it exists when the tip holds a `workflow.toml` or an agent file, and agent files with no workflow are `workflow_missing`, which invalidates the set.
- **Unknown keys** (decision 4). An unknown key anywhere in a definition file (a front-matter key, a workflow key, a `take` condition, `manyhands_managed` included) is a problem and makes the file invalid, so that a misspelled restriction cannot be dropped silently. A definition written for a newer Manyhands is invalid on an older one.
- **`take`.** `readiness` takes only `ready` (`blocked` is `invalid_value`): this RFC lists readiness among the conditions and also says the dispatcher never takes a blocked ticket, so `blocked` could never match. Each alternative is available to the dispatcher as the ticket filter of Ticket fields with readiness `ready` and closure open (which, as in the ticket filters, includes closing tickets) plus the two factory conditions; the rules that the dispatcher never takes a ticket in no queue, closed or closing stay the dispatcher's. A list condition takes a list and nothing else (`status: open` is `invalid_value`; it must be `status: [open]`). A `metadata` condition is a non-empty mapping of a custom front-matter key to a text, integer or boolean value compared as text, as `--metadata key=value` compares it, with no "key present" form, and a key Manyhands owns is refused. `no_assignee: true` and `assignee` do not go together.
- **Lists and `close`.** An empty list is a problem (`empty_list`) in `statuses`, in `take`, in an alternative of `take` and in each of its list conditions (and an empty `metadata` mapping); everywhere else an empty list means none (`reserved_statuses`, `reserved_fields`, `serves` and `may_set`, whose empty or absent list means the agent may set no status). The action `close` is attached to at most one status, since step 5 of the approval check names "the one" status, and never to a reserved one (`duplicate_close`, `close_on_reserved`). Prompts take the seven placeholders and `{{` and `}}` for literal braces; any other brace is `invalid_placeholder`.
- **Which tip, and what the commands check** (decisions 3, 5 and 10). The dispatcher and `factory approve` read the published primary, `refs/remotes/<publication remote>/<primary>` as last fetched, in place of the clone's primary "as last fetched" alone. `agent list`, `agent show` and `agent check` read the root's local primary ref, which the writes commit to, and say for each file whether its blob equals the published primary's; they read refs, so they need neither the primary checked out nor a clean working tree and refuse in no mode, a pull-request repository included. Only `agent add`, `agent save`, `queue add` and `queue save` need the primary checked out, and each needs only its own file clean: uncommitted changes to other paths neither block a write nor enter its commit. A write in a pull-request repository is refused with the new result code `pull_request_mode` (blocked, exit 3), because `invalid_configuration`'s message would be wrong; `queue list` and `queue show` take no `--repo` and read every repository registered in the data directory in use.
- **Approval** (decisions 1, 2 and 8). The store keeps one approved version for each file of each source: only the latest version the operator approved or wrote runs, so a collaborator's revert to an older version waits for approval again. A write records approval of the file it wrote only when the file it replaced was absent or was the approved version; otherwise the write commits and the file still waits, so that a write never approves a pulled change nobody reviewed, and `factory approve` then shows the diff from the approved version, the pulled change and the write together. Cost: between a write and its publication, a running dispatcher sees the older published version as waiting and pauses the agents it affects until `repo sync`. `factory approve` lists each waiting file with its diff, and `factory approve --digest <d>` approves exactly the content the listing showed; it is unconfirmed and keeps no request record, and the skills hand it to the person. A file absent at a tip waits only when it is an approved `workflow.toml`, as a removal.
- **Governance** (decisions 9, 11, 13 and 15). A repository is `governed` by one covering source, `none`, in `conflict` when two or more sources cover it (every agent pauses for it, the sources named) or `unreadable`; registrations with one URL are one repository. Two clones of one hub are one source when their files are byte for byte the same, and the repositories they serve are in conflict when the files differ (decision 11). A registration whose definitions cannot be read is `unreadable`, and every other registration of the data directory is marked incomplete, naming it; the dispatcher pauses agents for incomplete governance, so one broken clone pauses the factory until it is fixed or unregistered (decision 9). Coverage only grows without approval (decisions 13 and 15): where approvals are read, a hub's approved `serves` counts together with its current one, so a deleted or unparsable hub workflow keeps its approved coverage until `factory approve` accepts the removal (a removal is listed and approved by a token of its own), and a hub that turns pull-request keeps its approved coverage until it returns to direct mode or the operator unregisters it, which amends "a hub in pull-request mode serves none" and its notice: the repositories it served stay paused, and the dispatcher says why. The `agent` and `queue` reads judge the tips alone and show the current coverage, so a hub in pull-request mode serves none there, as this RFC says. A `serves` URL that matches no registered repository is reported (`unmatched_url`) and invalidates nothing.
- **A stopped write** (decisions 12 and 14). A definition write journals its intent, commits from Git objects first, then updates the index entry and the working-tree file of its one path, and publishes nothing. A write interrupted at any point is finished by sending the same request again, which finds its own commit even when the primary has moved on; `operation resume` answers `original_request_required`, as for every other local write, and `operation abandon` ends the write and reports the path whose index entry or file may lag the commit.

## The factory directory

```
~/.local/share/manyhands-factory/       mode 0700; MANYHANDS_FACTORY_DIR overrides it
  factory.toml                          local settings, never committed
  store.sqlite3                         runs, ticket state, published commits, first-seen order, approvals, control requests
  data/                                 the dispatcher's MANYHANDS_DATA_DIR
  clones/<name>/                        the dispatcher's clone of each repository
  exchange/<worker>/in/                 written by the dispatcher, read-only in the sandbox
  exchange/<worker>/out/                written in the sandbox, read by the dispatcher
  workers/<worker>/                     the worker's data, clone, harness home, build output and package caches, rebuilt per run except build output and caches
  logins/<harness>/                     each harness's credential file
  logs/                                 one log per run
```

`factory.toml` lists the repositories to serve (name and remote URL, hubs included), which agents run and how many workers each has, the operator's identity, the worker and dispatcher names, the skill and plugin sources for harness homes, extra read-only paths the sandbox needs (a toolchain under the home, for example), the timeout, the maximum runs, the backoff, the poll interval and the notice command.

`factory setup` runs at the operator's terminal. It creates the directory, clones each listed repository into `clones/`, approves each host's key in `data/` after showing the fingerprint, registers and enables each clone, sets the dispatcher's identity in each clone's Git configuration, and imports and selects the key the operator names (`--key`) in `data/`. Manyhands has no clone operation today; Cycle planning chooses between a library clone over Manyhands' transport and the repositories skill's `git clone` procedure.

## The dispatcher

- **Process** (decision 11). `manyhands-cli factory run` takes an exclusive lock on `/tmp/manyhands-factory.lock`, opened read-only so any account can lock it, so one dispatcher runs per machine (PRD `MH-OPS-003`). It unlocks a passphrase key once at start when run in a terminal, or uses ssh-agent; a key it cannot use stops it before any work. It polls each clone on the interval with the library's `poll once`, on its own timer. A repository in pull-request mode is skipped, and a hub in pull-request mode serves none, with a notice to the operator (PRD `MH-OPS-001`).
- **Consent** (PRD decision 2). `factory run` is the operator's standing consent: the dispatcher prepares and confirms its own synchronizations and closes. Each runs as an ordinary Manyhands operation in `data/`, with its journal, attribution (`command` `factory`) and recovery.
- **Choosing work.** A worker holds a ticket from the moment the dispatcher gives it the ticket until it lets go; that is its in-progress ticket. A free worker takes its in-progress ticket if it still matches, and otherwise the first ticket, across the repositories its agent serves, that matches the agent's `take` and is not held, flagged, parked, stuck or with a factory-field problem, by priority and then ULID. A worker that is gone from `factory.toml` lets go of its tickets, and another worker of the same agent may take them.
- **Before a run.**
  1. Poll the ticket's repository. Write the worker record (`worker`, `worker_since`) on the ticket in the dispatcher's clone and publish it with `item sync`, unless it is already there. A conflict parks the ticket.
  2. Write a pack of the published primary and the ticket's published branch, and their refs, to `exchange/<worker>/in/`, a directory only the dispatcher writes.
  3. In the sandbox with no network: empty the worker's folder except its build output, create the clone from the pack, register it local-only (decision 5) in the worker's data directory with the worker's identity, and materialize the ticket's worktree.
  4. Rebuild the harness home (decision 15), then run the harness in the sandbox in the ticket's worktree, with the prompt filled in.
- **After a run.**
  1. In a fresh sandbox with no network: write a pack of the worker clone's branches and a plain-text list of its refs to `exchange/<worker>/out/`.
  2. Read the two files without following links, refusing anything that is not a regular file or is over a size limit, and index the pack into the dispatcher's clone under `refs/manyhands-factory/<worker>/<run>/`. A ref that names a missing object refuses the run.
  3. Run the guard. If it refuses, flag the ticket and stop here.
  4. Record every new commit in the store as published by the factory, then bring the worker's tip into the dispatcher's ticket branch: a fast-forward when the branch has not moved, otherwise a merge as `item sync` merges a remote copy. A conflict parks the ticket. Adopt each new ticket's branch as a local context. Publish each with `item sync`. Delete the run's quarantine refs.
  5. Read the ticket's new status and run the action the workflow attaches to it. When the ticket passes to another agent or a person, leaves the queue, or is flagged or stuck, clear the worker record and publish. A parked ticket keeps its record until the park is cleared; a stop keeps it, as the worker resumes after a restart.
- **A queue changed during a run** does not stop it; its work is checked and published as usual, and the next choice follows the new queue (PRD `MH-FIELD-001`).
- **Restart.** The store records each step. A dispatcher that stopped mid-step finishes its Manyhands operation through Manyhands' recovery, and a run whose results were never checked is checked before anything else (PRD `MH-TRUST-002`). A worker task that dies is restarted; its run counts as a failed run.

## The guard

Inputs, all in the dispatcher's clone: S, the ticket branch's commit the worker was given; T, the worker's tip for that branch; P, the published primary's tip; the published refs, meaning the remote-tracking refs as last fetched and nothing else. The dispatcher's clone has no grafts, shallow history, replace refs or alternates, and the guard refuses on any missing object.

1. **New commits** are those reachable from the worker's tips and not from the published refs. Each has the worker's identity as author and committer, at most two parents, each parent a new commit, a commit of the ticket's published branch or a commit of the published primary, and a commit time within the run.
2. **Refs.** Only the ticket's branch and new tickets' branches may differ from what the worker was given. The primary, other ticket branches and document branches must be unchanged or absent.
3. **Where a change came from.** Let B be the merge base of T and P, and M the merge base of S and B. A path is the agent's change when T's version differs from S's, unless the primary brought it in: T's version equals B's and S's version equals M's. This is judged on the net result, so a merge of an old commit, an "ours" merge or a hand-built merge is judged by what it leaves behind.
4. **Under `.manyhands/`, refuse by default.** The agent's changes may only be:
   - the ticket's `ticket.md`, a regular file that parses as conforming with no factory-field problem, compared key by key: `status` may move from the status the run began with to one in the agent's `may_set` that is not reserved; `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and the workflow's reserved fields do not change; other keys, the title and the body may change;
   - new regular files in the ticket's comment folder, each conforming, with `created_by` the worker's identity and `created_at` within the run.
   Nothing else under `.manyhands/` may change: not the configuration, not the definitions, not other tickets or comments.
5. **Elsewhere,** the agent's changes are the work under review and are allowed, except `.gitattributes` and `.gitmodules`, which a person changes.
6. **Paths.** No path in T may differ from another, or from a `.manyhands/` path, only by case or Unicode normalisation (NFC), or by trailing dots or spaces.
7. **New tickets.** A branch `manyhands/ticket/<id>` whose ID neither the dispatcher's clone nor the remote has must start from a published primary commit, and its changes from there are only that ticket's `ticket.md` and comments: conforming, with no `queue`, `assignee`, worker record or closure, a status that is not reserved, and comments by the worker.

A refusal refuses the whole run: nothing from it is published, its commits stay in quarantine for the operator to inspect with `factory status --id`, and the ticket is flagged with the rule and the path or commit (PRD `MH-DISPATCH-003`). `factory clear` deletes the quarantine refs; it never merges them.

Amended 2026-12-07 by Wave 07 Cycle 05 (vh-j4qek; the Cycle document's K-1 to K-16, decisions 1, 4, 5, 7, 10, 17 and 19, and the security review's rulings S-3, S-5, S-6, S-7 and S-9; the Cycle's design D-1). The rules above stand except where the list below changes or sharpens them, and each item says what the code does. "Decision" followed by a number means the Cycle document's decision; this RFC's own are written "RFC decision". The Cycle's Known Limits list what these refusals cost. No example block of this RFC changes.

- **Inputs and the clone** (K-1, K-5, K-7). The guard reads P, the ticket's published branch and the published refs (every ref under `refs/remotes/<publication remote>/`) from the clone itself, once, at its start, so that its answer is about one state of them; the caller gives S as the ticket-branch ref the worker was given, the refs the worker was given, the refs it returned as a list exactly as the worker listed them, the worker's identity, the run's start and end, the governing workflow and the agent's definition, and the item IDs it knows. "Published" means reachable from a published ref, found by reading each commit. Only ticket and document branches name an ID (`refs/heads/manyhands/` and `refs/remotes/<publication remote>/manyhands/`): quarantine refs and other refs do not (S-6, K-13). Before anything else the guard refuses a clone that has `info/grafts`, a non-empty `shallow` file, a ref under `refs/replace/`, `objects/info/alternates`, or a commit-graph file or folder, since libgit2 trusts a commit-graph file without reading the commits.
- **Objects, trees and bounds** (K-2, K-3, K-4; decisions 7, 10 and 19, X-5). The guard refuses on any missing object, any object of the wrong type, and any tree that is malformed: an empty name, `.`, `..`, a name with `/` or `\`, a repeated name (a file and a folder of one name included), entries out of Git's order, a raw mode other than `040000`, `100644`, `100755`, `120000` or `160000`, a mode not written in its canonical form (so a zero-padded `040000` refuses, as Git's own checks refuse it), or a name whose special fold is `.git`. Where it needs a merge base, it reads both commits first and refuses two commits with none or with more than one. It counts what it reads across the whole check and refuses `too_large` past a bound: 10,000 new commits, 100 new tickets, 1,000 new comments, a ticket or comment file of 256 KiB, a changed `.md` file under `docs/` of 1 MiB, 64 MiB of parsed files, 1,000,000 distinct trees, 20,000,000 tree entries and 1 GiB of tree bytes in all (the entries the special-file comparison of the last item below compares count toward these), 8,000,000 snapshot paths and 512 MiB of their bytes in all, and tree depth of 128 and a path of 4,096 bytes. Each distinct version of a ticket file that the every-new-commit check parses counts toward the 64 MiB of parsed files (S-7, K-3). Every walk is iterative. The guard cannot bound a worker's pack, which is indexed before the guard runs: the dispatcher bounds it first, by its object count, its inflated size and its delta depth, since libgit2 follows a packed delta chain on every header read and a chain of N objects costs about N squared steps whatever the guard memoises (decision 19, obligation 9 for Cycle 07).
- **Rule 2, refs** (K-7). A returned ref outside `refs/heads/` is ignored: it is not judged and never published. Each other returned name must be a valid ref name without NUL, listed once and naming a commit, and the ticket's branch must be among them. S must be published. T must be S, or descend from S and be a new commit, or be reachable from the ticket's published branch and descend from S, so that a worker cannot move its branch onto another branch's published commit. A returned `refs/heads/manyhands/ticket/<ID>` that was not given, with a valid item ID, is a new ticket (rule 7); every other returned ref must have been given, at the same commit.
- **Rule 1, new commits** (K-8; decision 4). The new commits are those reachable from a returned ref under `refs/heads/` and not published, counted as they are enumerated. The time bound is the committer's time only, inclusive and to the second, with the run's start floored: an author time that a cherry-pick carries over is not judged. A commit with a second `author` or `committer` line, or a NUL in its header, is refused as an author or committer that is not the worker, since libgit2 reads the first line and stops a name at a NUL where Git's own formats read the last (S-5). A cherry-pick of a person's commit keeps the person as author and is refused; the agent makes its own commit.
- **Rule 3, the agent's changes** (K-6; decision 5). Let E be the merge of S's and B's versions over M's: B's when S's equals M's, S's when B's equals M's or S's, and a conflict otherwise; a path that is a file on one side and a folder on the other is a conflict, and so is every path below it. A path is the agent's change when T's version differs from E, or E is a conflict, a version being the object ID and raw mode, or absence. This replaces "unless the primary brought it in", which passes an "ours" merge that drops a change of the primary's, an attack the Testing section names: such a merge is now the agent's change, refused under `.manyhands/` and allowed elsewhere as work under review.
- **Rule 4, under `.manyhands/`** (K-10). "Regular" is mode `100644`, for `ticket.md` and for comments. S's and T's `ticket.md` must each be regular and parse as a conforming ticket. The protected keys are compared raw, per key, against S, a null value equal to an absent key: `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and every reserved field of the workflow, `priority` included only when the workflow reserves it. The status is S's, or one in the agent's `may_set` that the workflow does not reserve. The ticket's comment folder is `.manyhands/comments/<ticket ID>/`. A new comment is absent from S, a regular, conforming comment of the ticket whose parent, when it names one, is a comment of the ticket at T, with `created_by` exactly the worker's identity, `created_at` within the run, and an ID that no other item uses (K-13) and whose time is within the run; a change to or removal of an existing comment refuses. A passed run can lengthen a comment reply chain by up to 1,000 comments, so the readers of comment threads in the library are iterative and do not recurse per level (decision 18).
- **Rule 5, elsewhere** (K-12; decision 17). `.gitattributes` and `.gitmodules` refuse at any depth and under the aliases of rule 6. So does the forges' CI configuration, which a forge runs with the repository's secrets on a pushed branch and which is therefore a person's to change, as `person_only_file`, at net and in every new commit: `.github/workflows/` and `.github/actions/`, `.gitea/workflows/`, `.forgejo/workflows/`, `.gitlab/`, `.gitlab-ci.yml`, `.circleci/`, `.buildkite/`, `buildkite.yml`, `buildkite.yaml`, `buildkite.json`, `azure-pipelines.yml`, `azure-pipelines.yaml`, `.azure-pipelines/`, `Jenkinsfile`, `.travis.yml`, `bitbucket-pipelines.yml`, `.drone.yml`, `.woodpecker.yml`, `.woodpecker.yaml`, `.woodpecker/`, `appveyor.yml`, `.appveyor.yml`, `.cirrus.yml`, `.build.yml` and `.builds/`, each at the root and folded as in rule 6. The refusal does not cover an agent's unchanged code that a person's own workflow runs, so the publication remote must run no CI with the repository's secrets or a write token on `manyhands/ticket/*` branches (obligation 11 for Cycle 06). A changed `.md` file under `docs/` (the first part folded, so `Docs/` and `DOCS/` count, S-3) whose front matter names it a managed item is the ticket's work (RFC decision 17) and keeps its `id`, or moves with it, but may not carry an ID that another changed managed document has or that is known and is not the one E has at that path or at a path T no longer has.
- **Rule 6, paths** (K-9; decision 4). A name's fold is the name in NFC, each character upper- then lowercased, in NFC again, with trailing dots and spaces removed, so `ß` folds as `ss` and `ſ` as `s`; two names in one folder that differ and fold alike refuse, legitimate or not. A name's special fold also removes the code points Git ignores on HFS+, drops anything from its first `:`, and takes NTFS short names as their long names (`git~1` as `.git`, the `gitmod` and `gitatt` prefixes and their hashed forms, `manyha~1` to `manyha~4` as `.manyhands`). In every tree of T and of each new ticket's tip, a name that is not UTF-8 refuses, and so does a root entry that folds specially to `.manyhands` without being exactly `.manyhands`, or that has the shape of a short name: one to six characters, `~` and one or more digits, at most eight characters, as libgit2's NTFS check reads it (S-9).
- **Rule 7, new tickets** (K-11, K-13). The ID must be unknown to the caller, to every ticket and document branch and published ref of the clone (not to a quarantine or other ref), to the folders and files at P and S and to the run's other new items, a new or changed managed document included, and its time, taken from the ULID, must be within the run. Every parent of a new commit reachable from its tip is a new commit or reachable from P, and from the merge base of the tip and P its changes are only its own `ticket.md`, absent at the base, and new comments in its own comment folder; any other differing entry, a folder included, refuses. Its `ticket.md` is regular and conforming, with no non-null reserved field, no `closed_at` or `closed_by`, and an unreserved status.
- **Every new commit** (K-14; decisions 1, 7, 10 and 17, X-7). The guard judges paths on the net result, as decision 7 says, and also checks every commit, parents first: the assigned ticket's `ticket.md`, where present, has a status that is S's or allowed and the protected keys as S has them; each new ticket's has no non-null reserved field, no closure key and no reserved status; and every other ticket's `ticket.md`, and every path that folds specially to `.gitattributes` or `.gitmodules`, or lies in the CI configuration of rule 5 (a CI folder compared at its second part, so `.github/workflows` is one version), has a version that one of the commit's parents has. A run that sets a reserved status in one commit and restores it in a later one is therefore refused, though it leaves nothing behind. Each name this comparison compares counts toward the 20,000,000 tree entries above. A person's comment is not inferred from these commits: an intermediate commit can add and remove comments with any author in other tickets' folders, and only the net result is the agent's (obligation 12).
- **Order and answer** (K-15). The checks run in a fixed order, and the first refusal is the answer: the clone, the returned names and S, the new commits counted, T, rule 1, rule 3, rule 6, rule 4, rule 5, rule 7, and every new commit, which is reported under rule 1. A refusal names the rule (or the repository checks), the subject (the repository, a ref, a commit, an object or a path) and a reason from a fixed list. A pass names the refs to publish (the ticket's branch only when T is a new commit, and each new ticket's), the new commits, the new tickets' IDs, S's status as the status the run began at, and T's status. The guard writes nothing to the clone, and any error reading it refuses.

## The approval check

Run in the dispatcher's clone after a poll, against the commit the close's preview names (`context_oid`), call it T, and the published primary's tip P:

1. **The approval** is the most recent person's change (decision 13) on T's history that set the status to the approval status. Two such commits, neither an ancestor of the other, refuse.
2. **No later person's change of the status.** A person who moves the status away after approving revokes the approval.
3. **The close status** was set by a run that began at the approval status, as the store records.
4. **Content.** Let A be the approval's commit and B the merge base of T and P. X is A's tree, or, when A does not contain B, libgit2's merge of A and B with no conflicts and no attribute merge drivers; a conflict voids the approval. With the ticket's `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since` and its comment folder set aside, T's tree must equal X's (PRD decision 1).
5. **The status** at T is the one the `close` action is attached to.

A void or missing approval hands the ticket back with the reason (PRD `MH-DISPATCH-004`). The dispatcher then confirms the close it prepared, so the close runs against exactly T; a close that stops for recovery is reported and not retried.

Amended 2026-12-07 by Wave 07 Cycle 05 (vh-j4qek; the Cycle document's K-16 to K-20, decisions 2, 3, 6, 11, 12, 15, 16 and 20 (decision 20 amends K-18); the Cycle's design D-2). The steps above stand except where the list below changes or sharpens them, and each item says what the code does. The Cycle's Known Limits list what these voids cost. No example block of this RFC changes.

- **Inputs and the order** (K-17, K-20). The check takes the clone, the ticket's ID, the publication remote's name, T, P (the published primary the close will merge with), the workflow, and the store's records as an interface that the dispatcher implements: whether a commit was seen from the remote, whether the factory published it, and the status the run that published it began at. It reads whether a commit was seen, not the order in which it was seen. The clone checks, the object checks and the bounds of the guard apply to it. The ticket's published branch must exist and its tip must be reachable from T, or the approval is void. The steps then run in the order 1, 2, 5, 3, 4. A commit's status is the `status` value of the ticket's `ticket.md` at that commit, read as a string after any YAML tag, and none when the file is absent or over its size bound.
- **A person's change** (K-17; decisions 3 and 13). A person's change is a commit reachable from T that the store does not record as published by the factory and whose author is not at `manyhands.invalid`. Whether the dispatcher saw it come from the remote matters only to step 1: an unseen commit can revoke but cannot approve, so a person's approval reaches the factory only once the dispatcher has fetched it.
- **Step 1, the approval** (K-18; decisions 3, 11 and 20). A commit sets a status when its status is that value and no parent's is. The candidates are the person's changes seen from the remote that set the approval status. A is the candidate that every other candidate is an ancestor of, so a later approval cures two earlier ones on parallel lines; when no candidate is such, the approval is void as `concurrent_approvals`, naming the first candidate in ID order that is concurrent with an earlier one. This replaces "two such commits, neither an ancestor of the other, refuse" for every later approval of the ticket. A commit with no parents sets the status when its `ticket.md` has one, from nothing (decision 20). With no candidate there is no approval.
- **Step 2, revocation** (K-18; decisions 3 and 20). A person's change that changes the status, is not A and not an ancestor of A, and does not end at the approval status revokes the approval, whether or not the dispatcher saw it come from the remote, so a person's change on a parallel line made before the approval and merged after it revokes. A commit after A (one whose parent is A or has A as an ancestor) changes the status when it differs from that of every parent that is A or has A as an ancestor; any other commit changes it when it differs from every parent. A commit with no parents changes it only when its `ticket.md` has a status, which it sets from nothing, so a parentless commit without the file revokes nothing (decision 20, amending K-18). A person's merge from a stale checkout that keeps the approved status therefore does not revoke, and a merge that keeps another line's status against the approved line does.
- **Step 3, who set the close status** (K-18; decision 12). Step 3 follows every parent that carries the close status, T included, to the commits that set it. Each must have been published by a run that began at the approval status, as the store records, and must have A as an ancestor, so a later run cannot carry an older close status forward past a revocation. Every other commit on those paths that the store holds as published, or whose author is at `manyhands.invalid`, must also come from such a run, the dispatcher's own commits (authored exactly as `Manyhands Factory <noreply@manyhands.invalid>`) excepted. A commit at the factory's address that the store does not hold as published therefore voids the approval as `close_not_from_approved_run`; the dispatcher must commit as that identity exactly.
- **Step 4, content** (K-19; decisions 2, 6, 15 and 16). The approval check merges file by file and does not call libgit2's tree merge, which reads the operator's attributes and merge drivers and cannot be told not to. X is A's tree when A is B or has B as an ancestor, and otherwise the merge of A's and B's trees over their merge base. For each path the merge takes the side that differs from the base, either side when they agree, and, when both changed a regular file and the modes resolve, libgit2's file merge of the contents, which reads no attributes. Anything else is a conflict and voids the approval with the path: a file on one side and a folder on the other, modes that clash, a file merge that is not clean, a file changed on both sides that is over 16 MiB or of more than 1,000,000 lines on any side (decision 15), and a file renamed on one side and edited on the other, since no rename detection takes part. T is then compared with X, the conforming comments of the ticket left out on both sides. The ticket's `ticket.md` must have the same mode and, when both sides parse, the same body and the same raw front matter without `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since`; keys and nulls are matched exactly, without reading through YAML tags, except that a null and an absent `parent` are alike and a null, an empty and an absent `deps` are alike, `deps` being compared as a set. Any other key added after the approval voids it, even with a null value (decision 16). When both sides changed `ticket.md` the merged content is compared by bytes. Every other path must have the same version, and the first path that differs voids the approval.
- **The close's own merge** (K-19; decision 6). After the comparison, the merge of T and P over their merge base must have no conflict, file by file as above, so that a primary that has moved since and conflicts with the ticket voids the approval, and a person merges it and approves again. The close's own merge reads attributes and could otherwise combine conflicting changes that nobody reviewed.
- **Step 5 and the answer** (K-20). T's status must be the one the workflow attaches `close` to; a workflow with no `close` voids the approval. The answer is the approval's commit and its author when the approval holds, and otherwise the step, the reason and the commit or path.
- **Reading and calling** (K-3, K-17). The check reads the ticket's status at every commit reachable from T, so its time grows with the repository's history, and a malformed tree on the path to the ticket's file anywhere in that history voids every approval of the ticket for good, since history cannot be fixed; a person closes it. It writes nothing to the clone. The dispatcher holds the repository's lock from the check through the close and checks against the commit the close's preview names and the primary the close will merge with.

## Workers

- **Environment.** `workers/<worker>/` holds its data directory, its local-only clone of the ticket's repository, its harness home, its build output (`CARGO_TARGET_DIR` and the like) and its package caches (`CARGO_HOME`, the npm cache and the like). Only build output and package caches survive between runs (decision 20).
- **Sandbox.** bubblewrap with `--die-with-parent --unshare-pid --unshare-ipc --new-session`, mounting by allow-list: the system directories read-only (`/usr`, `/etc`, `/nix` and the Nix daemon socket, and the extra paths in `factory.toml`), an empty home, a private `/tmp` and runtime directory, the worker's folder (its caches included) and its exchange folders. The Nix store, read-only, is the only package store workers share. Nothing else of the operator's home or the factory directory is mounted, so keys, agents' sockets and other workers are absent rather than hidden. Set: `MANYHANDS_DATA_DIR`, the build output, cache and harness-home variables. Unset: every variable not on an allow-list.
- **Network** (decision 19). The harness needs its model. A new network namespace with user-mode networking (pasta) gives outbound connections but no access to the host's loopback services, abstract sockets or link-local addresses. A worker does not start without `pasta`, and `factory check` reports it missing.
- **Harnesses.** Built-in profiles for Claude Code, Codex and OpenCode give the command (as the script's), the home variables, the credential file, the rate-limit patterns (the script's) and the login command. A custom harness gives the same in `factory.toml` as an argument list with `{prompt}`, `{model}` and `{worktree}`.
- **The harness home** (decision 15) is created empty for each run and filled from the configured skill, plugin and settings sources with the script's path rewriting. The harness's credential file is bind-mounted from `logins/<harness>/`, shared by every worker of that harness, as one person's concurrent sessions share it. Nothing else a run writes there survives. `factory login --harness` runs the login in the sandbox with an otherwise empty home.
- **Agents' writes.** The agent uses `manyhands-cli` with `--repo` set to its clone's root; every write is local, and `item sync` and `repo sync` answer `publication_off`.

## Safety rails, notices and operating commands

- **Rails** as the PRD states (`MH-OPS-002`). The timeout ends the harness with `SIGTERM`, then `SIGKILL` after 60 s. A run counts toward stuck when it made no new commit, timed out, failed or was ended by `factory stop --now`; its commits are still checked and published. A rate-limited run counts toward neither limit. Reaching the maximum makes the ticket stuck.
- **Notices** (decision 14). `notify = ["notify-send", "Manyhands factory"]` runs once per recipient, with `MANYHANDS_NOTICE_REPO`, `_TICKET`, `_SLUG`, `_TITLE`, `_REASON`, `_DETAIL` and `_RECIPIENT` in its environment and the same as one JSON object on standard input. Values have control characters removed and are capped at 1 KiB. Recipients follow PRD `MH-DISPATCH-005`; the operator's identity is in `factory.toml`. With no command, notices go to the log and the status view.
- **Logs and views.** Logs, the status view and `factory follow` strip terminal escape sequences. The dispatcher writes no key material, passphrase or credential anywhere; a harness's own output is logged as it is, in the 0700 factory directory.
- **Commands** (CLI contract amendment):

| Command | Does |
| --- | --- |
| `factory setup [--key <path>]` | creates or updates the factory directory and its clones, at a terminal |
| `factory check` | the self-check: sandbox (probing from inside that keys, sockets, the home and the host's loopback services are absent), harnesses, logins, definitions, key |
| `factory login --harness <name>` | signs a harness in under the factory's own login, in the sandbox |
| `factory run [--once \| --until-idle \| --dry-run]` | the dispatcher, resident; `--once` runs one ticket, `--dry-run` shows what each worker would take |
| `factory stop [--now]` | asks the running dispatcher to stop after current runs, or at once |
| `factory status [--watch] [--id <ticket>]` | workers, tickets, elapsed time, run counts, last results, paused agents and why; a ticket's refusal or park |
| `factory follow [--worker <name>]` | follows a run's log |
| `factory approve [--digest <d>]` | lists definition changes waiting, or approves one |
| `factory clear --id <ticket>` | clears a flagged, parked or stuck ticket |
| `queue list`, `queue show --name <name>` | queues across repositories, and a queue's tickets |
| `agent add`, `agent save`, `agent list`, `agent show`, `agent check` | agent definitions |
| `queue add`, `queue save` | the workflow's queues |

`factory run` is the CLI's first resident command: it prints a line per event and, with `--json`, one JSON object per line. The others follow the JSON v1 envelope. On a platform other than Linux, `factory setup`, `check`, `login` and `run` answer a new code, `platform_unsupported`; the rest work (PRD `MH-TRUST-003`).

## Conflicts and parked tickets

A conflict met while publishing leaves a pending synchronization conflict in the dispatcher's clone. The operator resolves it with Manyhands' conflict commands run against `data/` (`MANYHANDS_FACTORY_DIR`'s `data/` as `MANYHANDS_DATA_DIR`), then `factory clear`. The resolution commit carries the dispatcher's identity, since that is the clone's identity; the store records that the operator resolved it. A resolution that changes the ticket's content voids any approval by the approval check's own rule.

## Desktop

The ticket details gain Queue, Priority and Assignee rows, edited like Project and Team, with suggestions: queues from the definitions the repository has and from loaded tickets, identities from loaded tickets' assignees and closers and comments' authors. Priority is a number field. Worker and Since show read-only when present. The ticket list gains queue and assignee filters. The drafts store carries the three fields, with the draft-file version change vh-j39te already needs.

Amended 2026-12-05 by Wave 07 Cycle 02 (vh-s86v0, `01M91AKXWABH7V40A19JQ0ZV8E`): the desktop differs from the above in these ways:
1. The header shows Queue, Priority, Assignee and Worker as chips when the ticket has them, as well as the details' rows. The details name the worker's time "Worker since".
2. The list's queue and assignee filters each choose one value, or none, with No queue and Unassigned for the tickets without one, where the command line's flags repeat.
3. The list has no priority order or filter; the command line has both.
4. Priority is a text field that accepts only a whole number written without a sign, space or leading zero, and refuses anything else with a message, where this section says a number field.
5. Identities are suggested from loaded tickets' assignees and closers only, not from comments' authors: agents comment under their own identities, and an assignee is a person. Identities at `manyhands.invalid` are left out.
6. Queues from the repository's definitions join the suggestions when the later of Cycles 02 and 04 lands; until then Queue suggests the queues of the loaded tickets.
7. The drafts store carries the three fields in draft-file version 2, which this Cycle introduces, so the draft-file version change that vh-j39te needs is a later one, version 3, for its own keys.

## Registry and index

- `discovered_items` gains `queue`, `priority`, `assignee`, `worker` and `worker_since`; `item_problems` gains the four codes.
- `repositories` gains `publication` (`on` or `off`), default `on`, set by `repo enable --local-only`. A local-only registration needs no remote, key or host trust.
- The factory's store is its own SQLite file, never part of a Manyhands data directory.

## Skills and documents

- The working-on-a-ticket skill's loop mode is replaced by a factory mode: write through the CLI, never publish, commit before stopping, leave the result in the ticket's status and comments, set only the statuses the agent may set.
- The tickets and finding-work skills describe the new fields and flags. A new skill, `manyhands-factory`, covers definitions, the operating commands, and the rule never to run Git in a worker's folder.
- `scripts/ticket-loop` and loop mode are removed once this project's tickets run through the factory (PRD `MH-FACTORY-002`).

## Related tickets

- **vh-4wqvr** (`01M90D98FFCP5BR6S9QRAFWG80`): lands first; the fields Cycle adds the five keys to `TICKET_KEYS` and its flags beside `--metadata` (decision 3).
- **vh-wahys** (`01M90DJNSAKDKAE9PQZT1Q04NX`): declared fields cannot redeclare an owned key.
- **vh-0tcrp** (`01M7JJ02N7XR3T2D6XT7BMV7TE`, registration without a remote or key): local-only registration (decision 5) delivers the part of it the factory needs.
- **vh-0ry0a** (`01M6K42GPWY8GSCXX8MXXKE462`): decision 18.

## Testing

- **Library unit tests** carry most of it: the field parsers and problems; filters and order; definition parsing, validation and hub conflicts; choosing work; rails with an injected clock; the store's restart cases. The guard and the approval check get table-driven tests over local `git2` repositories, one row per rule and one per attack in the security review: an "ours" merge, a merge of an old commit restoring a reserved status, a deleted comment, a forged comment author, a hand-built merge tree, an octopus merge, a parent from another ticket's branch, a case-folded path, a non-regular `ticket.md`, a planted ticket on the assigned branch, a person's revocation.
- **The dispatcher end to end, as a library test,** with a fake harness (a script that runs scripted `manyhands-cli` commands in the worker's clone), the poll's test seam and a new test seam for publication, through implement, review, approval and close, with a guard refusal and a conflict. The CLI's integration targets cannot reach those seams, so they cover the new inputs, flags, orders, `agent` and `queue` commands and local-only registration only.
- **bubblewrap** cases run where `bwrap` exists and probe from inside the sandbox, as `factory check` does.
- **One SSH case:** the dispatcher publishes and closes over the SSH harness, proving the pieces connect.

## Risks

- **Agents read everything published and can reach the network.** A prompt-injected agent can send the repository's content to anyone, as the script's agents can today. Accepted: the model already sees it.
- **The guard is the boundary.** A fault in it or in the approval check could publish or merge unapproved work. The tests above, and a refusal by default, are the mitigation.
- **Rebuilding the clone per run** costs a checkout and a recompile of the repository's own crates; dependencies and build output persist. Each worker also fills its own package caches once. Measure.
- **A worker's own caches and build output persist between its runs,** so a run can plant code that the same worker's later runs execute, on any repository it serves, though never another worker's. Accepted as the price of not starting cold every run. Planning may remove configuration files from the caches (a Cargo `config.toml`, an `.npmrc`) before each run.

## Left to planning

- The library shape of local-only registrations, and of materializing a ticket's worktree in one.
- How the dispatcher indexes a pack into its clone, and adopts a new ticket's branch as a local context.
- The store's schema, and the control protocol between `factory stop` and `factory run`.
- The clone step of `factory setup`.
- The desktop's layout for the new rows.

## Suggested Cycles

1. **Ticket fields** (after vh-4wqvr): the five keys, problems, index columns, CLI inputs, flags and order, the relationships ordering, skills.
2. **Desktop fields**: rows, suggestions, list filters, drafts.
3. **Local-only registrations**: decision 5.
4. **Definitions**: files, parsing, validation, hubs, `agent` and `queue` commands, definition approval.
5. **The guard and the approval check**: library only, with the attack table.
6. **The dispatcher**: factory directory, setup, store, choosing work, the exchange, publishing, the close action, notices, rails, operating commands, with the fake harness.
7. **Workers**: sandbox, network, harness profiles, harness home, login, check, follow.
8. **This project's factory**: its definitions, the factory-mode skill, the first real tickets, and retiring `scripts/ticket-loop`.

## Required evidence

The PRD's journeys, run on this project with real harnesses, and one hub serving two repositories, as the PRD's success evaluation requires.

## Open questions

None. The owner answered the draft's three on 2026-12-04: they are decisions 19 to 21.
