---
name: manyhands-finding-work
description: "Use when you need to find out what exists in a Manyhands repository before acting: listing or filtering tickets and documents, what is ready or blocked, what depends on what, finding a ticket by short code, reading an item, comments or folders, or checking whether what you see is current."
---

# Finding work

Read the [overview](../manyhands-overview/SKILL.md) first. JSON answers, the envelope and `--repo` are in [CLI conventions](../manyhands-overview/references/cli-conventions.md); codes are in [errors and exit codes](../manyhands-overview/references/errors-and-exit-codes.md). This skill is reads only, except `index refresh` (it rewrites the local index, not the repository, and needs `--request-id`): nothing else here writes, asks the person or needs `--request-id`. Looking first is how you avoid a duplicate ticket, a path clash or a stale save. To change what you found: [documents](../manyhands-documents/SKILL.md), and `manyhands-tickets` for tickets.

Every verb here takes `--repo <repo-root>`, the repository's main checkout root, and fails with `usage_error` without it. Reads also accept a worktree path (only writes refuse one with `not_repository_root`), but pass the root. A repository Manyhands does not know answers `repository_not_registered`: see "Not registered" in [recovery](../manyhands-recovery/SKILL.md). Add `--json`. The human output is one short line per item, the ID first and the title last, and leaves out most fields, including the observation token.

## Look first, in this order

1. `repo inspect` and `index status`: is the repository registered, and is the index current ("Is what I see current")?
2. `ticket list --closure open` for open work, `ticket ready` for what can start now, `ticket blocked` for what is waiting and why.
3. `document list` and `folder list` for documents and where they are.
4. `ticket show --id` or `document show --id` for the one item you will touch. Its `observation` is the token a save needs.

Two cautions about step 1 and 3. `index status` `current` can coexist with an item that is missing from a list, because a commit made outside Manyhands is not seen until `index refresh`. And a list shows an item's fields, with `body` and `source` null: read the item with `ticket show` or `document show` before you decide what it says.

```sh
manyhands-cli --json ticket list --repo <repo-root> --closure open
manyhands-cli --json ticket ready --repo <repo-root>
manyhands-cli --json ticket blocked --repo <repo-root>
manyhands-cli --json document list --repo <repo-root>
manyhands-cli --json folder list --repo <repo-root>
```

## The shape of every list

A list answers `data.items` (an array), `data.complete` and `data.index`. Lists are never silently truncated: when `complete` is `true` you have all of them. When it is `false` the last refresh could not read some directory and items may be missing; run `index refresh` (see "Is what I see current" below) and read again before you conclude something does not exist. `data.index.state` (`current` in every run here) and `refreshed_at` say how fresh the index behind the list is.

Order: documents by path then ID; tickets by most recent change first (`changed_at`), then ID; folders by path. On a build with ticket fields (Wave 07 Cycle 01), `ticket list --order priority` lists tickets by `priority`, smallest first, tickets without a priority after every ticket with one, then by ID (oldest first); `--order changed` is the default and the order above, and nonconforming entries follow the tickets in either. On that build `ticket ready`, `ticket blocked` and the tickets of each `ticket plan` batch are in the priority order too, so the first ready ticket is the most urgent one; `ticket list --ready` and `--blocked` keep the changed order unless you add `--order priority`. On an older build `ticket ready` and `ticket blocked` list the most recently changed first, `--order` is a `usage_error`, and no order is a priority. Never read any other order as a priority: the default is recency.

An item in a list or a show has these fields. A list leaves `body`, `source` and `observation` null; only a show fills them.

| Field | Meaning |
| --- | --- |
| `id` | The item's ULID. Null for a Markdown file that is not yet a managed document (see "Documents"). |
| `kind` | `ticket` or `document`. |
| `path` | Repository-relative path. A ticket is `.manyhands/tickets/<id>/ticket.md`. |
| `title`, `type`, `status`, `project`, `team` | The ticket's fields. `type` and `status` are free text the person chooses. A document has only `title`; the others are null. |
| `slug` | A ticket's short code, such as `sc-ch8gg`. Null on a document. |
| `closure` | A ticket: `state` (`open`, `closing` or `closed`), `closed_at`, `closed_by` (set when the state is `closing` or `closed`), `merged_at` (when the closure reached the main branch as this clone recorded it: set only by `ticket show` for a closed ticket this clone saw arrive, otherwise null, and null in every list), and `publication`. `closing` is a closure that the ticket's own branch holds and the main branch does not (a pull-request close, or an interrupted direct one): it counts as open for the ticket's dependents. `publication` is `pending` or `published` for a closing ticket in a pull-request repository in `ticket show`, and null in a list, in a direct repository and for any other state. Null on a document. |
| `parent`, `deps` | A ticket's parent ID, and `deps`: a list of `{id, state}` (`open`, `closing`, `closed` or `unresolved`; the parent's `state` reads the same way). |
| `pull_request` | A ticket or a document: where its pull request is opened, `{source, target, forge, url}` with `url` possibly null, once this clone gave a link (a pull-request close, withdraw or promote answer, or a ticket's `item sync`). Filled by `ticket show` for a ticket that is not `closed` (null once the main branch holds the closure, whether or not this clone gave a link), and by `document show` for a document read from its active context while the main branch does not hold the document (null once it does). Null in every list, and for an item with none. |
| `merged_at` | A document: when the main branch's current copy arrived, as this clone recorded it (for an edit in progress, the time of the version the main branch holds), as a time in UTC to the second. Set only by `document show`, null in a clone that never saw it arrive, for a ticket (its time is `closure.merged_at`) and in every list. |
| `readiness` | A ticket: `state` (`ready`, `blocked` or `closed`) and `reasons`; a dependency that is closing gives the reason `closing_dependency`. |
| `context` | Where this copy lives: `kind` `active` (the item's own branch and worktree) or `primary` (the main branch), plus `branch`, `worktree`, `head_oid`. `kind` `invalid` is an item whose own worktree is broken and that only its branch holds: it is there and needs repair, and nothing was read from it (every field but `id` and `kind` is null, `path` is `.manyhands/worktrees/<ID>`). See `context_problem` under `problems`. |
| `queue`, `priority`, `assignee`, `worker`, `worker_since` | A ticket's fields, on a build with ticket fields (Wave 07 Cycle 01): each null when the ticket has none, and always null on a document. `priority` is a whole number (smaller is more urgent); `assignee` and `worker` are `Name <address>`; `worker_since` is a time in UTC, as `closed_at` is. A value that is not valid reads as null and adds a problem (next row). An older build has none of these keys in an item, and a ticket file's own keys of these names appear in `unknown_metadata`. |
| `problems` | Findings with a `code`, `path` and `guidance`: those of a nonconforming file and, on a build with ticket fields (Wave 07 Cycle 01), a conforming ticket's own field problems, `invalid_queue`, `invalid_priority`, `invalid_assignee` and `invalid_worker`. Empty for a healthy item. A `context_problem` at `.manyhands/worktrees/<ID>` means the item's own worktree or branch is broken: the item is here and a read still succeeds (from the main branch's copy when it has one, with that problem added; as an entry of `context.kind` `invalid` when only its branch holds it). Its `guidance` says which of six things is wrong and what to do; a list shows such an entry under every filter, and `comment list` of it answers `complete` false with the problem in `data.problems`. An answer of `ok` with a `context_problem` is not a healthy item: tell the person, and see [recovery](../manyhands-recovery/SKILL.md). |
| `changed_at`, `change_source` | When it last changed, and `git_commit` or `uncommitted` (an edit not yet committed). |
| `body`, `source`, `observation` | Show only: the content, the whole file, and the token for a save. |
| `unknown_metadata` | Front matter Manyhands does not know; kept as is. A ticket's `slug`, `parent` and `deps` are not in it, and on a build with ticket fields (Wave 07 Cycle 01) neither are its five fields above. On a build with front-matter metadata (vh-4wqvr) the writes can set these keys, and `--metadata` filters on them (below). |

An item that has its own branch is listed once, as its `active` copy. Use `context.worktree` as `--context` for `path observe`, never as `--repo`.

## Tickets

Open and closed come from `closure.state`, never from the `status` text: a ticket whose status says `closed` is still open until `ticket close` ([concepts](../manyhands-overview/references/concepts.md)).

| Command | What it answers |
| --- | --- |
| `ticket list` | Every ticket, open and closed, unless filtered. Filters, all exact matches: `--status`, `--type`, `--project`, `--slug`, `--closure open\|closed\|closing\|all`, and `--ready` or `--blocked` (the two together are `usage_error`); on a build with front-matter metadata (vh-4wqvr), also `--metadata key[=value]`, below; on a build with ticket fields (Wave 07 Cycle 01), also `--team`, `--queue`, `--assignee`, `--priority`, `--no-queue` and `--no-assignee` (each repeatable as "any of") and `--order changed\|priority`, below. An unknown value matches nothing: `--status nope` is an empty list with exit 0. |
| `ticket ready` | Open tickets whose every dependency is closed. Takes `--status`, `--type`, `--project` and, on a build with front-matter metadata (vh-4wqvr), `--metadata`, and on a build with ticket fields (Wave 07 Cycle 01), the field filters below. It lists by priority then ID on that build, as above. It never lists a closing ticket itself, so use `ticket list --closure closing` to find one. |
| `ticket blocked` | Open tickets that are not ready, each with `readiness.reasons`: `{code: open_dependency, ids: [...], complete: true}` per open dependency, and `closing_dependency` (the same shape) for a dependency that is closing: it stays blocked until the main branch holds that closure. A closing ticket itself is not listed. It takes the same filters as `ticket ready`, and on a build with ticket fields (Wave 07 Cycle 01) lists in the same order. The relationships RFC names more reasons (an unresolved dependency ID, membership of a cycle); they were not provoked here. |
| `ticket deps --id <ID>` | The tickets this one depends on (`--direction down`, the default), the tickets that depend on it (`up`) or both; `--depth <n>` limits it. `data.dependencies` and `data.dependents` are flat lists with `id`, `state`, `slug`, `title` and `depth` (1 is a direct dependency). A ticket reached twice is marked `repeated`. |
| `ticket children --id <ID>` | Direct children (a ticket's `parent` is this ID). Empty when none. |
| `ticket cycles` | Every dependency or parent cycle, open or closed. Empty `items` when there are none. |
| `ticket plan` | Open tickets in `data.batches` (`batch` 1, 2, ...): everything in a batch can be worked in parallel (in different worktrees; writers on different items do not block each other on a build with the concurrent-writers change, and an older build wants one write at a time: [CLI conventions](../manyhands-overview/references/cli-conventions.md), "Other writers in the repository"), and its open dependencies are in earlier batches. `data.unplannable` holds tickets behind a cycle or an unresolved dependency. Takes the list filters, `--metadata` and the field filters included; on a build with ticket fields (Wave 07 Cycle 01) each batch lists its tickets by priority then ID, and the batches and their numbers do not change. A closing ticket counts as open when the batches are numbered and is then left out of them, so a batch keeps the number it has in the plan of every ticket and the numbers listed can skip. |
| `ticket critical-path` | The longest chain of open, plannable tickets by dependency, in order, as `data.items`. A closing ticket has no length and is not on the chain. |
| `ticket find --slug <code>` | Tickets whose short code matches, ignoring case. No match is an empty list, not an error. `ticket list --slug` filters the same way. |
| `ticket show --id <ID>` | One ticket, with `body`, `source` and `observation`, and the only read that fills `closure.publication` and `pull_request`. `--path` with `--context` names it by path instead. Human output adds `Publication: pending` or `Publication: published`, `Merged at: <time>` when it is set, and a pull request line when it has them; on a build with front-matter metadata (vh-4wqvr), it also prints one `Metadata: <key> = <json>` line for each key of `unknown_metadata`, after `Team:`; on a build with ticket fields (Wave 07 Cycle 01), it prints `Queue:`, `Priority:` and `Assignee:` after `Team:` (`-` when there is none) and `Worker:` and `Worker since:` when the ticket has a worker record, before the `Metadata:` lines, and a document prints none of them. |
| `ticket check --id <ID> --deps <ULID,...> --parent <ULID>` | A read-only trial of a relationship change before you save it (no input file, no request ID). Give `--deps` once, comma separated, and at least one of `--deps` or `--parent`: it checks exactly what you give, so give the ones you are keeping too. The answer is a success; read `data.rejection`: null means the change would be accepted, otherwise `{code, ids}`, for example `relationship_cycle` listing the tickets on the cycle. |

```sh
manyhands-cli --json ticket list --repo <repo-root> --closure open --project <project>
manyhands-cli --json ticket deps --repo <repo-root> --id <ITEM_ID> --direction both
manyhands-cli --json ticket plan --repo <repo-root>
manyhands-cli --json ticket find --repo <repo-root> --slug <short-code>
manyhands-cli --json ticket check --repo <repo-root> --id <ITEM_ID> --deps <ULID>,<ULID>
```

### Filtering by the ticket fields

On a build with ticket fields (Wave 07 Cycle 01), `ticket list`, `ticket ready`, `ticket blocked` and `ticket plan` take `--team`, `--queue`, `--assignee` and `--priority` beside `--status`, `--type` and `--project`, and each of those seven may be repeated: a ticket matches when its value is any of those you gave, and different flags must all match ("any of"). `--no-queue` and `--no-assignee` select tickets that have none. A build without ticket fields (0.2.2) answers `usage_error` (exit 2) for each new flag, and for a repeated `--status`, `--type` or `--project` it keeps only the last value, so there give each once and select by the rest yourself.

```sh
manyhands-cli --json ticket list --repo <repo-root> --closure open --queue implementation --queue review --priority 1 --priority 2
manyhands-cli --json ticket ready --repo <repo-root> --queue implementation --no-assignee
manyhands-cli --json ticket list --repo <repo-root> --closure open --order priority
```

- Values are compared exactly and case-sensitively, like `--status`. `--queue ""` is accepted and matches no ticket, since no queue is empty.
- `--priority` takes one to ten digits whose value is at most 2147483647. Anything else (`+1`, `0x1`, `1.0`, `-1`, `00000000001`) is a `usage_error`, and so are `--queue` with `--no-queue` and `--assignee` with `--no-assignee`. There is no `--no-priority`.
- A ticket whose field is not valid counts as having none, so `--no-queue` selects it and `--queue` does not. These filters pick tickets from a list: they never change what is ready, or a batch's number.
- `--ready`, `--blocked` and the order above work with them; `ticket critical-path` takes no filter.

### Filtering by the project's own front-matter keys

On a build with front-matter metadata (vh-4wqvr), `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` and `document list` take `--metadata key[=value]`. You may repeat it, and every one you give must match: unlike the field flags above, which match any of the values given. Before ticket fields it was the only flag that repeated. A build without it (0.2.2) answers `usage_error` (exit 2) for `--metadata`: there, read the list and select by `unknown_metadata` yourself.

```sh
manyhands-cli --json ticket list --repo <repo-root> --closure open --metadata wave=06 --metadata reviewed
manyhands-cli --json ticket ready --repo <repo-root> --metadata tags=cli
manyhands-cli --json document list --repo <repo-root> --metadata status=draft
```

- `--metadata wave` matches an item that has the key `wave`, whatever its value, `null` included. `--metadata wave=06` matches a key whose value is the string `06`, a number or boolean written the same way (`3`, `3.5`, `true`), or a list with an element that matches (`tags=cli`). `--metadata wave=` matches an empty string. A `null`, an object or a list inside a list never matches a value.
- Text is compared exactly and case-sensitively, like `--status`. The text splits at its first `=`, so a key cannot hold one.
- An empty key, and a key an item never lists as `unknown_metadata`, are `usage_error` rather than an empty list: `id`, `title` and `manyhands_managed` and `manyhands_kind` for a document, and those with `type`, `status`, `project`, `team`, `closed_at`, `closed_by`, `slug`, `parent` and `deps` for a ticket, and on a build with ticket fields (Wave 07 Cycle 01) `queue`, `priority`, `assignee`, `worker` and `worker_since`: use the field flags for those. An unknown key that is not owned matches nothing: an empty list, exit 0.
- An entry that is not a conforming item is still listed, whatever the filter, with its `problems`.

Ready and blocked come from the dependencies, not from status words: a ticket is ready when it is open and every dependency is closed, and closing a ticket makes its direct dependents ready. In a pull-request repository a ticket is closing, not closed, from the close until the pull request merges and a `poll once` brings the main branch forward, so its dependents stay blocked with `closing_dependency` until then. (A document has no closing state: in a pull-request repository `document promote` publishes its branch and gives a link, and `document show` gives that link as `pull_request` until the main branch holds the document, [documents](../manyhands-documents/SKILL.md), "Promote in a pull-request repository".) Run `ticket ready` for the live answer. These views read the index, so check that it is current first.

## Documents and folders

- `document list` has one filter, `--metadata` (above), on a build with front-matter metadata (vh-4wqvr); on 0.2.2 it has none and `--metadata` is a `usage_error`. Select by `path` or `title` yourself in either case. Look for your path before you create a document ([documents](../manyhands-documents/SKILL.md)): two unpromoted documents may hold the same path, and the list then shows both.
- An item with `id: null` is a Markdown file under `docs/` that Manyhands does not manage yet; its `problems` say why (`missing_front_matter`, `missing_field`). Repairing it is in [documents](../manyhands-documents/SKILL.md).
- `document show --id <ID>` reads one document; `document show --path <path>` only finds a document that is on the main branch, unless you add `--context <worktree>`. In a pull-request repository its `pull_request` is the link this clone gave when the document was promoted, while the main branch does not hold the document; the check uses the last fetch, so a merge this clone has not fetched still shows the link.
- `folder list` returns `{path, empty}` per folder, parents included. It shows folders made with `folder create` and folders that hold documents on the main branch; `empty` says which.

## Comments

`comment list --repo <repo-root> --id <ITEM_ID>` lists an item's comments: `data.items[]` each with `id`, `author`, `created_at`, `body`, `parent_id` (null for a top-level comment), `depth` and `path`, plus the item's `context`. An item with none is an empty list; an ID that is not an item is `item_not_found`. Writing a comment is [comments](../manyhands-comments/SKILL.md).

## Is what I see current

These are all reads you run alone.

```sh
manyhands-cli --json index status --repo <repo-root>
manyhands-cli --json poll status --repo <repo-root>
manyhands-cli --json operation list --repo <repo-root>
manyhands-cli --json repo inspect --repo <repo-root>
```

- `index status`: `data.state` (`current` in every run here; the contract also names `stale`, `never_refreshed` and `unavailable`, which were not provoked), `refreshed_at`, `item_count`, `context_count`, and `problems` (the same findings as an item's `problems`) with `problem_count`. On a build with the fast-writes change (ticket vh-f3wts), `stale` also means an item's index step is owed, as after a write that stopped once its commit was made, until a later refresh or that write's resume indexes it (from the library tests). `pending_operations` lists local operations such as a local sync conflict, and omits remote ones (a remote conflict, a blocked sync, a close stopped at publication; verified), so do not rely on it: `operation list` is the check, and a non-empty list is for [`manyhands-recovery`](../manyhands-recovery/SKILL.md).
- The index is a cache of the repository. Manyhands' own writes update it at once. A commit made outside Manyhands (a person's `git commit`, a merge, a pull) is not seen until the index is refreshed: after one, `document list` omitted the new file while `index status` still said `current` (verified). On a build with the fast-writes change (ticket vh-f3wts) a write indexes only what it changed, and its `effects.discovery` `current` means only that, so a later save or create of another item does not bring an outside commit or edit in either (verified: a save of one ticket answered `current` and left another ticket's outside commit out of `ticket list`). Meanwhile `ticket show` or `document show` of an item whose file changed on disk reads the file and answers `data.index.state` `stale`, though lists and `index status` still say `current` (verified, for a commit and for an uncommitted edit). On an older build every write refreshed the whole index; [CLI conventions](../manyhands-overview/references/cli-conventions.md), "Other writers in the repository", says which build does what. `index refresh --repo <repo-root> --request-id <REQUEST_ID>` brings it up to date on either; you run it alone, and it is not confirmable. One exception, on a build with ticket fields (Wave 07 Cycle 01): if an older build has written to the same data directory since (a released desktop beside this CLI), lists and `ticket ready` can show tickets without their fields while `ticket show`, which reads the file, answers `data.index.state` `stale`; `index refresh` does not bring the fields back, and `index rebuild` does (from the design; not run here). [`manyhands-polling-and-index`](../manyhands-polling-and-index/SKILL.md) covers refresh, rebuild and the schedule.
- `poll status` says whether polling a shared remote is on (`enabled`, `paused`, `interval_seconds`, `latest_outcome`, `next_eligible_at`). A repository with no remote shows the defaults and nothing observed. Whether other people's work has arrived is [sharing and sync](../manyhands-sharing-and-sync/SKILL.md) and [`manyhands-polling-and-index`](../manyhands-polling-and-index/SKILL.md).
- `operation list` lists operations that still have work to do (an interrupted write, sync or promotion). Empty `items` means none. A non-empty list is for [`manyhands-recovery`](../manyhands-recovery/SKILL.md).
- `repo inspect` shows `registered`, `head_branch`, `identity_state` (`available` or `required`), `local_branches` (including `manyhands/ticket/<id>` and `manyhands/document/<id>` branches of items in progress), `remotes` and, on a build with the change, `operations`, the unfinished operations in the shape of `operation list`. If those cannot be read it still answers, with `operations` empty and the problem `operations_unreadable`: run `operation list` for the reason. On a build with vh-5qq1g it also has `pull_requests`, the items whose pull request link this clone gave and which is still outstanding, each `{id, kind, slug, pull_request}` with `pull_request` as `ticket show` gives it (a closing ticket, a withdrawn ticket whose link is kept, and a document the primary does not hold; never a closed ticket or a document the primary holds), documents before tickets: empty for a repository that is not registered, and when it cannot be read it is empty with the problem `pull_requests_unreadable` (run `ticket show` or `document show` on a linked item for the reason). Human output prints a `Pull request:` line for each. On a build with onboarding on a setup branch it also has `setup` (null, or the repository's pending setup with its state and pull-request link); a record that cannot be read gives `setup` null and the problem `setup_unreadable`.

## Codes you will meet

| Code (exit) | Meaning and next step |
| --- | --- |
| `usage_error` (2) | A missing `--repo`, a flag the verb does not take (an older build: any field flag or `--order`), `--ready` with `--blocked`, a bad `--closure` or `--order` value, or, on a build with ticket fields (Wave 07 Cycle 01), a `--priority` that is not one to ten digits at most 2147483647, `--queue` with `--no-queue` or `--assignee` with `--no-assignee`. Fix the command line. |
| `repository_not_registered` (3) | Manyhands does not know this repository. "Not registered" in [`manyhands-recovery`](../manyhands-recovery/SKILL.md); never `index rebuild` first. |
| `item_not_found` (2) | No item has that ID. Look with `ticket list` or `document list`. |
| `path_not_found` (2) | `--path` names nothing on the main branch. Use `--id`, or add `--context <worktree>`. |
| `invalid_id` (2) | An ID that is not a ULID, including a bad entry in `--deps`. |
