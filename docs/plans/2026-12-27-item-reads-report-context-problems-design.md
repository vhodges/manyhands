---
id: 01MAW6SQZJ8ZFR467W1TJR53AB
title: 'Item reads report an item''s context problems: design'
manyhands_managed: true
manyhands_kind: document
---
# Item reads report an item's context problems: design

Status: draft for the owner's review, 2026-12-27. Ticket: 01M5B163PQTE9C1T6NMHATR3KX, "Item reads must report the item's context problems instead of not found". Read against main at 544241029.

## Intent

When an item's own worktree or branch is broken, Manyhands tells the person the item does not exist. It does exist, and it needs repair. This change makes every item read say that: the item is here, its context needs repair, and which check failed. The desktop's recovery view (the banner "This item's context needs repair before it can be read from it.") then appears over a real read, and a script or an agent can tell a broken item from a deleted one.

## How it works today

Discovery treats each directory `.manyhands/worktrees/<ULID>` as the item's context and checks it (`read_item_context`, `src/repository/discovery.rs` about 1097-1242). Nine checks can make it `Invalid`:

| # | Lines | Stored message | Reason (this design) |
| --- | --- | --- | --- |
| 1 | 1130-1135 | the deterministic worktree path cannot be canonicalized | `unreadable` |
| 2 | 1136-1141 | the worktree is not registered by the repository root | `not_registered` |
| 3 | 1142-1149 | the registered worktree path cannot be canonicalized | `unreadable` |
| 4 | 1150-1155 | the registered worktree path does not match the deterministic path | `misplaced` |
| 5 | 1156-1161 | the registered worktree repository cannot be opened | `unreadable` |
| 6 | 1162-1169 | the registered worktree has an unexpected canonical workdir | `misplaced` |
| 7 | 1172-1177 | the worktree does not have a conforming authoring branch (detached, another branch, malformed name) | `wrong_branch` |
| 8 | 1178-1183 | the worktree path does not match its checked-out authoring branch (another item's branch) | `wrong_branch` |
| 9 | 1195-1204 | the authoring branch's identified item is missing or invalid (including two files with the item's ID) | `item_missing` |

The index stores an invalid context as a `contexts` row of kind `invalid` and one `problems` row (code `context`, the message as its stored guidance), and no item rows (`persist_context`, `src/repository.rs` about 9039-9131). `invalid()` drops the validation problems it had collected, so the `duplicate_id` problems behind check 9 are lost.

What the reads answer, for the two cases this design covers:

| Read | Item on main, its worktree invalid (typically a document being edited) | Item only on its branch, its worktree invalid (every open ticket made with `ticket create`) |
| --- | --- | --- |
| `show_item` by ID | main's copy, `context.kind` `primary`, no problem | `item_not_found`, no recovery action when the index is current |
| `list_tickets`, `list_documents` | main's copy | absent, and `complete` still true |
| `comment list` | main's comments only | `item_not_found` |
| `index_status` | `context_problem` at `.manyhands/worktrees/<ULID>`, fixed guidance "Repair the item's branch or worktree, then refresh the index." | the same |

No read serializes the stored message, so nothing says which check failed. No command repairs any of the nine conditions: the fix is by hand in Git, then a refresh. The desktop already has the recovery banner (`src/desktop/view/item/banners.rs` 243-273, no actions) keyed on an item's `context_problem` and `branch_problem` (`src/desktop/model/item.rs` 75-80), and its one real-read test (`an_item_whose_context_is_rejected_shows_the_librarys_answer_and_no_context_choice`, `src/desktop/view/item_tests.rs` 467-527) pins today's `item_not_found`.

## Goals

1. An item whose own context is invalid reads as present and needing repair in `show_item`, `list_tickets`, `list_documents` and `comment list`, never as not found (owner, 2026-12-27).
2. Both cases: an item on main keeps its readable main copy and carries the problem; an item only on its branch is an entry with its ID, its kind and the problem (owner, 2026-12-27: "both cases").
3. The answer names what is wrong, as one of six reasons (five for the nine checks, and one for an unfinished Manyhands operation), each with its own fixed guidance (owner, 2026-12-27, for the sixth).
4. `index_status` keeps reporting the problem, now with the reason's guidance.
5. The content problems behind check 9 stay visible: every problem that context's validation found, `duplicate_id` and the item file's own conformity problems alike (the canonical schema RFC, lines 268-277, says they MUST be visible).
6. The desktop's recovery banner appears over a real read, and its real-read test asserts it.

## Non-goals

- A command that repairs a context. None exists, and building one is out of scope; the guidance names the Git steps.
- Readiness: a dependent of a branch-only item still reads its dependency as unresolved (`unresolved_dependency`), and `ticket ready`, `ticket blocked`, `ticket plan` and `ticket deps` are unchanged.
- Writes: every write keeps today's answer (owner, 2026-12-27). Since `show_item` now succeeds for a branch-only entry, the write paths that look an item up through it must still treat that entry as not found; "Writes" below lists them.
- Two cases where an item vanishes with no problem anywhere: a worktree entry that is a symlink or not a directory (skipped by `list_item_contexts`, about 745-754), and a local authoring branch with no worktree (`context materialize` already makes one). They go to a follow-up ticket.

## Anti-goals

- Never present content from the broken worktree, and never choose a copy for the person: no context chooser (desktop RFC, lines 69-70; Git RFC, lines 112-114). A branch-only entry has no title, fields, body or observation.
- Never serialize stored guidance text (F1's redaction rule: "DTO guidance is fixed text per code; stored guidance is never serialized"). The reason is a closed set; the guidance is fixed text chosen by it.
- Never make a read fail where it succeeds today: the item on main still reads main's copy, with its observation, as now.

## Approaches

The owner chose A on 2026-12-27.

- **A. The item carries its problem (chosen).** Every read returns an entry, and the broken context is one of the entry's `problems`. An item on main is its normal entry from main's copy with the problem added; an item only on its branch is an entry shaped like today's nonconforming entries (fields null), with its ID and kind known. Lists need this shape whichever approach is taken, since a list cannot answer an error for one entry; the desktop's banner already reads it; and the schema change is one new value, `invalid`, for `context.kind`. Its cost: `show` exits 0 for an item that cannot be used, so a script checks `problems` to notice.
- **B. A separate "needs repair" answer.** `show` of a branch-only item answers a new code (`context_invalid`, blocked, exit 3) with the reason and recovery `repo.inspect` and `index.refresh`. Clearer to a script, but it is A plus a second shape (lists and the item-on-main case still need A), and a new result code touches the result registry, the RFC's tables, the skills' error reference, golden fixtures and the exit tests, and the desktop's error view.
- **Dropped: keep `item_not_found` and add data.** The code would still say the item does not exist, which the ticket's first acceptance line rules out.

## The design

### What each read answers

**Item on main, its own worktree invalid.** Every read that returns the item returns main's copy exactly as today (`context.kind` `primary`, its observation, its comments), and adds one problem to the item's `problems`:

```json
{"code": "context_problem", "path": ".manyhands/worktrees/<ULID>", "target_id": null, "guidance": "<the reason's fixed guidance>"}
```

`target_id` stays null: the contract sets it only for the five relationship codes (`schemas/v1/problem.schema.json` line 53, `src/repository/read/dto.rs` 40-46).

**Item only on its branch, its worktree invalid.** `show_item` by ID answers success (`ok`, exit 0) with an entry, and the same entry is listed:

```json
{
  "id": "<ULID>", "kind": "ticket", "path": ".manyhands/worktrees/<ULID>",
  "title": null, "type": null, "status": null, "project": null, "team": null,
  "queue": null, "priority": null, "assignee": null, "worker": null, "worker_since": null,
  "closure": null, "slug": null, "parent": null, "deps": [], "readiness": null,
  "pull_request": null, "merged_at": null, "unknown_metadata": {},
  "body": null, "source": null, "observation": null,
  "context": {"kind": "invalid", "branch": "manyhands/ticket/<ULID>", "worktree": "<the main checkout's root>", "head_oid": null},
  "changed_at": null, "change_source": null,
  "problems": [{"code": "context_problem", "path": ".manyhands/worktrees/<ULID>", "target_id": null, "guidance": "<the reason's fixed guidance>"}],
  "index": {"state": "current", "refreshed_at": "..."}
}
```

- **The entry sits at the broken folder, in a "Needs repair" group** (owner, 2026-12-27). Its `path` is `.manyhands/worktrees/<ULID>` for both kinds, and its `context.worktree` is the main checkout's root, so that `worktree` joined with `path` names the broken folder, as an entry's path is relative to its own context's worktree everywhere else. A document's own path is not looked up: it cannot be read from the broken copy, and a lookup in the branch's last commit can fail. `context.branch` is the item's authoring branch, `manyhands/<kind>/<ULID>`, and `head_oid` is null, since nothing was read. `list_documents` thereby lists entries outside `docs/`, which sort before every `docs/` entry by path; the desktop shows every entry of context kind `invalid`, ticket or document, in its own "Needs repair" group rather than in the document tree (Desktop, below).
- **`kind`** is the kind of the item's authoring branch: from the branch the worktree has checked out when its name is `manyhands/<kind>/<ULID>` for this ID, otherwise from the one local branch `manyhands/ticket/<ULID>` or `manyhands/document/<ULID>` that exists in the root repository (my call). When neither gives one kind, no branch says what the item is: the directory is a stray, it gets no entry, `index_status` still reports it, and `show_item` answers `item_not_found` as today, which is then true.
- **When the kind is decided** (my call): when discovery observes the invalid context, and it is stored with the context's row. That observation also reads whether those two local branches exist, and they join the invalid context's basis, so a refresh observes the context again when either is created or deleted (today an invalid context's basis records only its checkout, `src/repository/discovery.rs` about 926-950, and a refresh observes a context again only when its basis moved). Reads stay index-only. The index RFC's rule that each context's rows come from that context alone gains this: an invalid context's observation includes the root's two authoring branches for its ID.
- **`ticket show --id`** of an entry whose kind is document answers `item_not_found`, as for any item of the other kind today.
- **The schema changes:** `schemas/v1/item_context.schema.json`'s enum gains `invalid`, and `schemas/v1/item.schema.json`'s descriptions, which say a null `id` means a nonconforming entry and a null `readiness` means a document or a nonconforming entry (line 4 and the `readiness` description), gain this entry: an ID with `context.kind` `invalid`, null `readiness` and empty `deps`. Problem codes have grown within v1 before (`invalid_queue` and the others in Wave 07); this is the same kind of addition.

**Lists.** `list_tickets` and `list_documents` list a branch-only item's entry where they list nonconforming entries today (`list_items`, `src/repository/read/items.rs` about 3017-3092), and whatever the filter, as nonconforming entries are (owner, 2026-12-27). An item on main is listed from main's copy with the problem added, and the filters apply to it as to any item. `complete` keeps its present meaning: with the entry listed, a list that says `complete: true` does hold every item.

Code that takes "an entry with an ID" to mean "a conforming item that matched the filter" must treat an entry of context kind `invalid` as not conforming: `read_queues` (`src/repository/read/factory.rs` 367-371) leaves it out, so `queue show` never lists it in a queue or calls it ready (`queue_show` turns a null readiness into ready, 302-305); and the desktop's ticket rows (`src/desktop/view/tickets/row.rs` 95, `src/desktop/model/ticket_view.rs` 233 and 253) show it as needing repair. The builder searches for the other uses of `id.is_some()` on list entries.

**`comment list`.** For an item on main: main's comments, as today, with `data.problems` holding the `context_problem` and `complete: false`, since the comments on the item's branch cannot be read (my call). For a branch-only item: `items: []`, `complete: false`, `data.context` the invalid context, and `data.problems` holding the `context_problem`, instead of `item_not_found` (my call). `comment_list.schema.json` already has `problems` and `context`; its `problems` description, which today names only `retire_pending`, gains this case.

**`index_status`.** Unchanged in shape; the problem's guidance becomes its reason's.

**`show_path`.** Without `--context`, it answers for an item on main as `show_item` does (main's copy with the problem). `--context <invalid worktree>` keeps answering `invalid_path` (my call: a path inside a context that is not valid cannot be read, and the person reaches the item by ID).

**Recovery actions.** The answers above are successes and carry no envelope recovery actions, as a nonconforming file's read carries none; the next steps are in the guidance (my call).

### The six reasons and their guidance

The reason is stored with the problem when the context is observed, and the guidance is fixed text chosen by the reason. The code stays `context_problem` everywhere (my call), so the desktop, the skills and anything that matches the code keep working; nothing in the JSON gains a field. The alternatives were a `reason` field on every problem (it changes every golden fixture that holds a problem, for a field only a script would read) and one problem code per reason (everything that matches `context_problem` would have to learn six codes).

Proposed guidance (the builder checks each against what the verbs and Git actually do, and may reword):

| Reason | Checks | Guidance |
| --- | --- | --- |
| `unreadable` | 1, 3, 5 | "The item's worktree cannot be read. Check the folder and its permissions, then refresh the index." |
| `not_registered` | 2 | "The item's worktree folder is not a Git worktree of this repository. Move the folder aside; for an open item, recreate its worktree with context materialize; then refresh the index." |
| `misplaced` | 4, 6 | "Git records the item's worktree at another path. Move it back, or run git worktree repair, then refresh the index." |
| `wrong_branch` | 7, 8 | "The item's worktree has another branch checked out. Check out the item's own branch there, then refresh the index." |
| `item_missing` | 9 | "The item's branch has no valid copy of the item, or has two files with its ID. Fix the item's file on its branch, then refresh the index." |
| `operation_pending` | any of 1-9, while an unfinished operation holds the item | "An unfinished Manyhands operation holds this item's worktree. Find it with operation list and finish it, then refresh the index." |

**`operation_pending`** (owner, 2026-12-27). A close, promote, retirement or context cleanup cut off while it removed the item's worktree, or a materialization cut off while it made one, leaves the folder half there and its operation unfinished; the other reasons' guidance (move the folder aside) would be wrong while that operation can still finish the job. So while an unfinished lifecycle, retirement, cleanup or materialization record of the item exists, its `context_problem` takes this reason, whatever check failed. It is decided when the index is read (my call), from the operation records in the same registry, since an operation can end without the context being observed again; this goes beside the `retire_pending` problem, which reads also add to an item at read time (`src/repository/read/items.rs` about 566 and 1989). Which records count is the builder's, starting from the records `context materialize` already refuses on (`docs/RFC/cli-contract.md` line 217: an unfinished close, withdraw, branch, promote or cleanup record of the item), with the item's unfinished retirement and materialization records beside them.

A problem stored without a reason (a row an older build wrote, or the listing's "the worktree entry type cannot be read", which names no item) keeps today's guidance, "Repair the item's branch or worktree, then refresh the index."

### The problems behind check 9

When check 9 fails, every problem the validation of that context found is kept and stored with the invalid context (today `invalid()` drops them, `src/repository/discovery.rs` about 1112-1119), and is presented in the root's frame at `.manyhands/worktrees/<ULID>/<path>`: in `index_status`, and on the item's entry or main copy beside its `context_problem` (my call). For a ticket this is usually the ticket file's own problem (missing or malformed front matter, a missing field), since discovery collects one `ticket.md` per ID (about 1782-1793); for a document it may be `duplicate_id`. Where discovery leaves a source out before validation without recording why (a document whose front matter no longer parses, about 1813-1816), it records that source's conformity problem, so check 9 never fails with nothing to show.

### Storage

How the reason is stored is the builder's: a column on `problems`, or a stored code per reason that reads back as `context_problem`. The registry migration follows the existing probe-and-add migrations. An older build that refreshes the same data directory writes these rows without a reason, and reads then show the fallback guidance; that is the known limit the index-versioning ticket (`01M4EHGE7YFBPRHY20X178572K`) is about, and nothing here makes it worse.

### Desktop

- The real-read test `an_item_whose_context_is_rejected_shows_the_librarys_answer_and_no_context_choice` flips: the real read of a branch-only item with an invalid context shows the recovery banner, with the problem's guidance and path, and no context choice. A second row covers an item on main: main's copy with the banner over it.
- The tests that inject a fake `ContextProblem` (`src/desktop/view/item/header_tests.rs`) may stay or move to the real read; the builder decides.
- A "Needs repair" group (owner, 2026-12-27): the tickets view and the documents view each show their kind's entries of context kind `invalid` together, by ID, apart from the other rows and outside the document tree, and opening one shows the recovery banner. Where the group sits follows the views' existing conventions; its tests check which entries land in it and what opening one shows, not its look.
- `CONTEXT_PROBLEMS` also lists `branch_problem`, which the library only reports for the root checkout; the builder may leave it.

### CLI

`ticket show` and `document show` print a branch-only entry the way they print a nonconforming file's read today: its ID and kind, then its problems. `comment list`'s human output prints the context problem's guidance line (my call), if it does not already print `data.problems`, so a person running it sees why the list is empty or short.

### Writes

Every write keeps today's answer for an item whose context is invalid (owner, 2026-12-27). Today several write paths take `show_item`'s `item_not_found` as their own answer, so each must still see the branch-only entry as not found once `show_item` returns it (the builder confirms the list):

- the CLI's kind lookup `fill::read_any_item` (`src/bin/manyhands-cli/fill.rs` 120-136), which `comment add`, `item sync` and `item republish` use (`src/bin/manyhands-cli/discussion.rs` 74, `collaboration.rs` 72, `history.rs` 355): without it they would run against a broken worktree;
- the CLI's `context sync-local` and `resolve-local` lookups (`src/bin/manyhands-cli/local_sync.rs` 71 and 244);
- context prepare's `check_create` (`src/repository/mutation/bind/context.rs` 373-384) and document create's `prepare_create` (`src/repository/mutation/bind/document.rs` 445-457), which would answer `occupied_path`;
- the repair verbs' "held" check (`src/repository/mutation/bind/repair.rs` 381-385);
- `names_no_item` (`src/repository/mutation/bind/lifecycle.rs` 2632-2650, used at 1907 and 2102), which turns `context_missing` into `item_not_found` for close, promote and republish.

One library lookup for writes that answers `item_not_found` for an entry of context kind `invalid` (my call), used by all of them, keeps them alike. `save::read_item` (`src/repository/mutation/bind/save.rs` 89-117) already refuses an entry without a source and needs nothing.

### Contract text and skills

- `docs/RFC/repository-index-persistence-and-refresh.md`, "Per-context indexing" (about line 144): an invalid context's problems are also presented on its item, on the primary's copy when there is one and otherwise on an entry of kind `invalid`, with the reason's guidance; and the `duplicate_id` problems of an invalid context are kept.
- `docs/RFC/cli-contract.md`: the `ticket show`, `document show`, `ticket list`, `document list` and `comment list` rows (about lines 100-102, 188 and 195) gain this case.
- The rule that a problem's guidance is fixed text per code becomes, for `context_problem` only, fixed text per code and reason. The builder amends the RFC that states the rule (F1 recorded it as a Cycle decision).
- Skills, edited under `skills/` and installed again (AGENTS.md): `manyhands-finding-work` (the item fields table gains context kind `invalid` and an item's `context_problem`) and `manyhands-recovery` (what to do for an item whose context needs repair).

## Constraints

- The read contract stays v1, and changes only by addition.
- No content from an invalid context is read into an item's fields, and no stored text is serialized.
- The index's per-context rule holds: each context's rows come from that context alone, and presenting an invalid context's problem on the primary's copy is decided when the index is read.
- Testing strategy (AGENTS.md): library unit tests first, table-driven, with a registry in a tempdir; no new SSH case, since the transport does not change; one golden fixture per contract, not per scenario.

## Tests

- **Reads (library).** One table-driven test: the six reasons (`operation_pending` with an unfinished record of the item in the registry) × item on main and branch-only × ticket and document, through `show_item`, `list_tickets` or `list_documents` (with a filter that excludes the item's fields), `comment list` and `index_status`. Each row checks the code, path, guidance and context kind, and that no field of a branch-only entry is filled.
- **The stray directory.** A worktree directory for an ID with no authoring branch: no entry, `index_status` reports it, `show_item` answers `item_not_found`.
- **Discovery.** The reason is stored for each check, and check 9's `duplicate_id` problems are kept.
- **Golden fixtures.** One new read golden for a branch-only entry (`tests/fixtures/read_v1/`) and its CLI twin (`tests/fixtures/cli_v1/`), since `invalid` is a new value of the contract; no existing golden holds a `context_problem`, so none changes.
- **Writes.** One table-driven test, a row for each write path listed under "Writes", that a branch-only item with an invalid context still gets today's answer, and that `queue show` leaves the entry out.
- **Desktop.** The flipped real-read test and its item-on-main row, and a model test that entries of context kind `invalid` go to the "Needs repair" group in both views.
- **Which targets run** (AGENTS.md's table): `--lib repository::discovery` and `discovery_rebuild`; `--lib repository::read` and the `read_*` targets the `src/repository/read/` row names; for `schemas/` and the fixtures, `cli`, `mutation_contract` and `read_contract`; `--bin manyhands desktop::item` and the desktop release lint; `--lib skills::` and `--test cli skills::`; the `docs/RFC/` row's tests for the RFC edits. Under "A changed answer", the tests that name today's `item_not_found` or `complete` for this case run by exact name: at least the desktop real-read test above and `tests/read_items.rs` about 5005-5008 (`git grep` finds the rest).

## Left to the builder

- How the reason is stored, and the migration.
- The final guidance wording, checked against Git and `context materialize`.
- Where in `Presentation` and `ProblemPlacement` (`src/repository/read/items.rs` about 1087-1226) the problem is attached to the primary's copy, and how the lists build the branch-only entry beside `nonconforming_entries`.
- Whether the desktop's fake-problem tests stay.
- Which unfinished records make `operation_pending`, and how the read finds them.
- The follow-up ticket for the two silent cases is filed by the session that writes this design, once it is approved.
