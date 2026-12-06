---
id: 01M94602PC8W2RY0SFA7R86HK8
title: 'Wave 07 Cycle 02: Desktop Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 02: Desktop Ticket Fields

Ticket: vh-s86v0 (`01M91AKXWABH7V40A19JQ0ZV8E`), branch `manyhands/ticket/01M91AKXWABH7V40A19JQ0ZV8E`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 02 design](../plans/2026-12-05-wave-07-cycle-02-desktop-ticket-fields-design.md). Plan: [Cycle 02 implementation plan](../plans/2026-12-05-wave-07-cycle-02-desktop-ticket-fields-implementation.md).

Status: **approved**, 2026-12-05 (decision 7): revision 6, with the approval's edits in revision 7. Revision 1 had two independent reviews, and revisions 2 and 3 a scoped re-review each; revisions 4 to 7 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the final review. Implementation: authorized, 2026-12-05.

Revision history:

- Revision 1 (Cycle document `c86c9cb7`, design `e71255bb`, plan `9f0d292b`): first draft of the three documents, after the owner's decisions 1 to 4 on the outline presented in chat (2026-12-05).
- Revision 2: two independent reviews of revision 1 (source and feasibility: 1 Blocking, 6 Important, 9 Minor; contract, consistency and completeness: 3 Blocking, 12 Important, 16 Minor), each finding checked against the source or its authority before it was applied. The blockers were a test edit outside the plan's allowed paths, the missing case where Cycle 04 lands first, and no test of the restore or of the review with the three fields.
- Revision 2 (Cycle document `56ae1bd8`, design `e6481aa6`, plan `3921a043`) had a scoped re-review with an adversarial angle on the draft migration, the review and the save gate (0 Blocking, 2 Important, 10 Minor).
- Revision 3: its findings. The two Important ones: a draft written before this build, of a ticket that already had a queue, opened a review that called the queue the item's change (now migrated from the draft's own source, design R-2); and the hand-off of the definitions' queues to Cycle 04 could leave it to neither (now one rule for both Cycles, checked just before each close, R-12).
- Revision 3 (Cycle document `aff97001`, design `acb2613f`, plan `e4ecd62c`) had a scoped re-review of its changes, with an adversarial look at the migration (0 Blocking, 1 Important, 8 Minor).
- Revision 4: its findings. The Important one: the documents disagreed on when the wiring runs if Cycle 04 is found merged before the close check (now: at any check, R-12). Not independently reviewed.
- Revision 5 (from revision 4: Cycle document `155fcf8a`, design `7e9b20d5`, plan `278621a3`): the owner's decision 6 on the rulings named for their eye, which removes comments' authors from the assignee suggestions. Not independently reviewed.
- Revision 6 (from revision 5, `90d7fe15`): the Required Contract's clauses made one numbered list, so the desktop numbers them; formatting only.
- Revision 6 (Cycle document `1c284e92`, design `e4e18c48`, plan `2d10205f`) was approved by the owner (decision 7).
- Revision 7: the approval's edits only: decision 7, the status lines, the Open Questions, and the notes left on other tickets. Not independently reviewed.

## Purpose And Authority

This Cycle brings Cycle 01's ticket fields to the desktop. The ticket details sheet gains Queue, Priority and Assignee rows, edited as Project and Team are, with suggestions, and checked before a save; Worker and Worker since show read-only when a ticket has a worker record; the header shows the four as chips when present; the ticket list filters by queue and by assignee; the conflict view names the five keys; and the drafts store carries the three fields, in a new version of its file that still reads the old one. A ticket without the fields looks and saves as before.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`: its "Desktop" section; decisions 1, 3 and 12; the "Ticket fields" forms.
2. The [Implementation Queues PRD](../PRD/implementation-queues.md) 0.2, approved 2026-12-04: `MH-FIELD-005`'s desktop parts, `MH-FIELD-001` ("a ticket's queue is shown wherever its other fields are"), `MH-FIELD-003` and `MH-FIELD-004` (the record "is information, not a lock").
3. [Cycle 01](wave-07-cycle-01-ticket-fields.md): its Required Contract (the forms, the write input, the item's fields), decision 3 and its known limits K-1 to K-3.
4. This Cycle's Product-Owner Decisions, below.
5. AGENTS.md, including its Testing Strategy (desktop behaviour, not appearance) and local test gate.
6. The documents this Cycle amends: the [desktop RFC](../RFC/desktop-information-architecture-and-editor.md) and, as the RFC asks, the [Wave 03 D3 design](../plans/2026-10-24-wave-03-desktop-03-rich-text-and-source-authoring-design.md) it points to (its details sheet, decision 14, R-27 and R-57); and the [Wave 03 D2 design](../plans/2026-10-20-wave-03-desktop-02-recoverable-drafts-design.md)'s draft format and its rule for the file's first version change (its R7), which this Cycle applies.

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC and PRD approved and on main | RFC `032c2ffc`, PRD 0.2 `2bb450ec`, both 2026-12-04 |
| Dependency | Cycle 01, vh-9h0d1: closed and merged at `831efe63`, 2026-12-05 |
| Ticket branch holds current main | `origin/main` `bf58dbc1` merged at `74912606` (merged, not rebased; published) |
| Running in parallel | Cycle 04, vh-r0fxr (factory definitions), planned in another session from 2026-12-05. Its own work touches neither `src/drafts/` nor the desktop's ticket views; the desktop wiring of its queue names falls to whichever of the two closes second (Exclusions) |
| Related open tickets | vh-j39te (details-sheet fields, `01M5X0YK5JQSMEZH59K38X8458`): ticket checkpoints only, no commit under `src/drafts/` |
| Other branches touching this Cycle's files | none at `bf58dbc1`: no `manyhands/*` branch differs from main under `src/desktop/`, `src/drafts/`, `tests/drafts/` or `tests/fixtures/drafts/` |
| Tickets using the fields | none on main at `bf58dbc1` |

## Scope

1. **The sheet's rows:** Queue, Priority and Assignee, viewed and edited as Project and Team are, for an existing ticket and a new one; Worker and Worker since read-only when the ticket has a worker record; a note where the file's value is invalid.
2. **Checks before a save:** a priority's and an assignee's form, and a queue's, with Save blocked and the reason given, as for an empty required field.
3. **Writes:** a save sends only the fields that changed; a create sends those that have a value.
4. **Suggestions:** queues from loaded tickets; identities from loaded tickets' assignees and closers; and queues from the repository's definitions if Cycle 04 lands first.
5. **Chips** (decision 1): Queue, Priority, Assignee and Worker, when present.
6. **The list's filters** (decision 2): queue and assignee, one choice each.
7. **Drafts:** the three fields in the draft, its file at version 2 with version 1 still read, and the comparison, review, restore and export carrying them.
8. **The conflict view** names the five keys.
9. **Documents:** the amendments to the desktop RFC, the D3 design, the D2 design and the Implementation Queues RFC's "Desktop" section; the Wave 07 document's Cycle 02 boxes.

## Explicit Exclusions And Downstream Obligations

- **Queues from definitions** (the RFC's "queues from the definitions the repository has"): definitions are Cycle 04's. The ticket gives the source to whichever of the two lands second, and Cycle 04's draft agrees (its R-17). The rule for both Cycles: the one that finds the other merged, at any of its checks, wires Cycle 04's `RepositoryService::declared_queue_names` into the queue suggestions; the last check is immediately before its own `ticket close`, after telling the other session, which holds its own check until that close is done, and there the wiring is its own reviewed task with the owner's approval again (design Part I, R-12). K-1.
- **Priority in the list** (decision 3): no priority column, sort or filter in the desktop list; the CLI has them (Cycle 01). K-2.
- **Editing the worker record:** Worker and Worker since are the dispatcher's (Cycle 06); the library has no write for them. The sheet shows them and never sends them. The record is not a lock (`MH-FIELD-004`): the sheet edits a ticket that has one as any other.
- **The new-ticket dialog** is unchanged: it holds Title and Type; the three are set in the new ticket's details.
- **No library or CLI change** beyond `src/drafts/`, the drafts store the desktop uses, and one compile-only test edit in `src/repository/context_retirement/acceptance_tests.rs` (design E-1). `TicketFieldsWrite`, the checks and the reads are Cycle 01's, used as they are.
- **The Problems section and Other fields** are unchanged: the four field problem codes are listed with the library's guidance, as now, and the five keys never appear among Other fields (Cycle 01).
- **No SSH-harness target:** every path this Cycle touches is under `src/desktop/`, `src/drafts/`, `tests/drafts/`, `tests/fixtures/drafts/`, `docs/` or the one `src/repository/context_retirement/` test file, none in AGENTS.md's SSH table, so the local gate is the fast tier alone.
- **vh-j39te** (other front-matter fields in the sheet) also changes the draft file. If this Cycle lands first, vh-j39te's keys need version 3, so that a desktop built from main between the two neither reads them nor drops them, and its note about `v2-ticket.json` changes (design E-3); a note is left on it at approval. If vh-j39te lands a draft version first, this plan stops to be grounded again.

**Notes left on other tickets at approval** (the planning skill's step 9): vh-j39te (the draft version and the fixtures) and Cycle 04 vh-r0fxr (whichever closes second wires the definitions' queues, checked immediately before each close).

## Departures From The RFC And Earlier Cycles

- The RFC's "queues from the definitions the repository has": only if Cycle 04 lands first (Exclusions, K-1).
- The RFC's "comments' authors": not a source of assignee suggestions. Agents comment under their own identities, set when Manyhands is initialized for the agent, so a comment's author may be an agent, and an assignee is a person (`MH-FIELD-003`; decision 6). Assignees and closers remain: only a person sets an assignee, agents never change `closed_by` (RFC "Ticket fields", the guard), and the dispatcher closes as `Manyhands Factory <noreply@manyhands.invalid>` (RFC decision 12), which is left out with every identity at `manyhands.invalid`.
- The RFC's and the ticket's "Priority is a number field": a text field that accepts only a whole number (decision 4).
- `MH-FIELD-005`'s "can filter tickets by the three fields" and "equality and 'any of' on queue … and assignee", and `MH-FIELD-002`'s "Lists of tickets can be filtered and ordered by priority", with RFC decision 21's "everywhere": the desktop list filters by one queue and one assignee and does not order or filter by priority (decisions 2 and 3, K-2); the CLI does all of these.
- The D3 Cycle's decision 14, "**Other front-matter keys stay read-only.** A document's status, date and author, and a ticket's other fields, are shown exactly as written in the chips and the sheet, never edited" (`docs/Cycles/wave-03-desktop-03-rich-text-and-source-authoring.md:615`; the D3 design `:1872-1873`), and the D3 design's R-57, suggestions are "the distinct values on the tickets the desktop has loaded": the three become named, editable fields, and identities are also suggested from the ticket's comments. Both are amended (design D-2).
- Cycle 01 decision 7's `--priority` accepts `01`; the sheet does not (design R-4, K-6).
- The D2 design's R7 makes a failed migration unreadable. A version 1 draft whose base source is missing or not a readable ticket is not treated as a failed migration: it stays readable with the three absent, since otherwise every version 1 draft of a new item would become unreadable (design Part A item 5, K-8).

## Required Contract

1. **Rows.** A ticket's details show Queue, Priority and Assignee after Team, each with its value, or as Project and Team show an absent one. Worker and Worker since (the RFC's "Since", named as the CLI's `show` names it) follow, read-only, only while the ticket has a worker record: the worker's identity, and the time as the library gives it. While a ticket is edited, its own or a new one, Queue, Priority and Assignee are text fields as Project and Team are; Worker and Worker since stay read-only. Where the file holds an invalid queue, priority or assignee, the field shows empty and says "The file's value is not valid; see Problems." until a value is typed; the Problems section lists the problem as today.
2. **Checks.** A field's text is kept exactly as typed, and an emptied field is absent. A queue must hold no control character. A priority must be `0` or a whole number written without a sign, space or leading zero, at most 2147483647. An assignee must be an identity, `Name <address>`, by Cycle 01's rule. A value that fails shows its message under the field, with the field marked as an empty required field is, and blocks every save the way an empty required field does: Save is disabled with the message as its reason, and the shortcut and the close dialog's Save refuse with it. The messages are the design's (Part B item 3).
3. **Writes.** A save sends each of the three only when its value differs from the value it was read with: a changed value is set, an emptied one removed. A field left as it was is not sent, so the file keeps its value, valid or not, and nothing is corrected (`MH-FIELD-005`); emptying a field whose file value is invalid sends nothing either (K-9). A create sends each of the three that has a value. The worker record is never sent and survives every save. A saved priority reads back as typed, so the tab's next save needs no review.
4. **Suggestions.** Queue suggests the distinct queues of the open and closing tickets loaded for the repository, and the ticket's own; and, if Cycle 04 landed first, the queues the repository's definitions declare. Assignee suggests the distinct identities among the loaded tickets' assignees, the closers of loaded tickets and the ticket's own assignee, each only if it is an identity and not at `manyhands.invalid`; never a comment's author (decision 6). They show, filter and fill the field as Project's suggestions do. Priority has none.
5. **Chips** (decision 1). The header shows a Queue, Priority, Assignee and Worker chip, after Team, each only when present; Assignee and Worker show the identity's name. Each opens the details with its row focused, as Project's does.
6. **Filters** (decision 2). After Readiness the list's filter bar has a Queue menu (Any queue, each queue, No queue) and an Assignee menu (Anyone, each identity, Unassigned), one choice each, offering the values of every loaded ticket whatever its lifecycle, and the chosen value while it is chosen. A ticket is listed when its value equals the choice exactly; No queue and Unassigned list those without one, an invalid value included. They act as Readiness does: the lifecycle counts ignore them, "more tickets match with other filters" counts what they leave out, Clear filters and Show all reset them, nonconforming and unreadable entries pass them, and they are not kept across restarts. Each button says its choice as Readiness's does.
7. **Drafts.** A draft holds the three fields as typed. Draft files are version 2 and hold them; a version 1 file is read with the three taken from the file it was based on, as the build that wrote it left them, and is written as version 2 at its next write; a version 1 or 2 file that cannot be read stays as it is, listed unreadable; a version 3 or later file is listed as saved by a newer Manyhands and kept byte for byte. Restore brings back the three as typed. The comparison and the review list Queue, Priority and Assignee after Team, and the review keeps a field only the item changed as the item has it. Export writes them, a valid priority as a number.
8. **Nothing else changes.** A ticket without the three fields and without a worker record shows, edits, saves and lists as before, apart from three empty rows in its details and two menus in the filter bar. A document's details, edits and saves are unchanged; every draft, a document's or a comment's too, is written as version 2 (K-4). The list's columns, sorts and order do not change.
9. **Conflicts.** The conflict view names `queue`, `priority`, `assignee`, `worker` and `worker_since` as Queue, Priority, Assignee, Worker and Worker since.
10. **Documents.** The desktop RFC, the D3 design, the D2 design and the D5b design say what clauses 1 to 9 say, and the Implementation Queues RFC's "Desktop" section notes where the desktop differs from it (design D-1 to D-3, D-5 and D-6). The Wave 07 document's Cycle 02 boxes are ticked through `manyhands-documents` after the close, with the owner's go-ahead.

## Acceptance And Exit Evidence

| # | Contract | Proof | Status |
| --- | --- | --- | --- |
| A1 | 1 | A view test of a ticket with the three and a worker record (the rows' values, Worker and Worker since read-only), one without (no Worker or Worker since row); a table over the three of a file's invalid value (empty, the note) | planned |
| A2 | 2 | A model table of the priority's form (`0`, `7`, `2147483647` valid; `01`, `+1`, `-1`, ` 1`, `1.0`, `2147483648`, `abc` not) and of the messages and the gate's reason; a view test where an invalid priority and an invalid assignee each block Save, `secondary-s` and the close dialog's Save with their message, and nothing is written | planned |
| A3 | 3 | A model table of the writes (unchanged, changed, emptied, an invalid value left alone, a create with and without values); view tests that set and clear each field through the sheet and find it in the committed file with the worker record intact, that keep a file's invalid value through a save of another field, and that create a ticket with the three; a saved priority leaves the base verified | planned |
| A4 | 4 | A model table of the suggestions (open tickets' queues; every ticket's assignee and closer; an invalid closer and a `manyhands.invalid` address left out); a view test of the offers under Queue and Assignee, a comment's author not among them; if Cycle 04 landed first, a definition's queue among the offers | planned |
| A5 | 5 | Header tests: the four chips when present, none when absent, each opening the details on its row | planned |
| A6 | 6 | A model table of the list's derivation with the two choices (exact value, No queue and Unassigned admitting an invalid value, nonconforming entries passing, the other-filters count); `narrowed`; the menu values keeping a chosen value no ticket has; a view test choosing each menu's value, and Clear filters and Show all resetting both | planned |
| A7 | 7 | Library tests: the priority parser; a ticket draft with the three round-trips; the new version 2 golden files round-trip; each version 1 file decodes and encodes as version 2; a version 1 ticket draft takes the three from its base's source; in the store, a version 1 file kept byte for byte until its holder writes it as version 2; a version 3 file is newer and survives the store; the comparison's eleven fields; export with a valid and an invalid priority. A model test of the review with the three (a field only the item changed kept as the item has it, and nothing sent for it). A view test that restores a draft holding the three as typed, an invalid priority among them, with Save blocked and its draft section listing them; and a version 1 draft of a ticket that has a queue, restored with no review and the queue shown | planned |
| A8 | 8 | The existing tests, with only the named edits; the static gates; the fast tier once at review-ready | planned |
| A9 | 9 | The conflict names' table (design E-12) | planned |
| A10 | 10 | The amended documents | planned |
| A11 | 1 to 7 | The owner's on-screen check on a release build with a throwaway data directory and repository: set, save and clear the three; an invalid priority blocks Save; the file-problem note; the chips open their rows; both menus, Clear filters and Show all; a draft kept across a forced quit and restored | planned |

## Product-Owner Decisions

Decisions 1 to 7 are of 2026-12-05. Decisions 1 to 4 answer the questions asked on the outline presented in chat before drafting; decision 6 answers the rulings named for the owner's eye; decision 7 is the approval.

1. **Chips when present.** Queue, Priority, Assignee and Worker chips show in the ticket's header when the ticket has the field, following `MH-FIELD-001`'s "shown wherever its other fields are". Chosen over rows in the details only, the RFC's "Desktop" section as written, which shows who is assigned or working only once the details are open.
2. **One choice per filter.** Each menu chooses one value, or none, like Readiness. Chosen over checkable "any of" menus matching the CLI's repeatable flags, which add menu state and labels for a case the desktop does not need yet.
3. **The list's order stays.** The desktop list gains no priority column, sort or filter; a known limit (K-2). Chosen over a Priority sort bringing RFC decision 21 to the desktop, which changes the list's columns and the tests that pin them, outside the RFC's "Desktop" section.
4. **Priority is a text field.** The same control as the other rows, refusing anything but a whole number. Chosen over the Kit's number input with step buttons, which needs rules for stepping from empty and at the limits.
5. **Managed documents.** The Cycle document, the design and the plan are authored as Manyhands managed documents and published with `item sync`, so the owner reviews them in the desktop; the execution ledger stays on the ticket branch (the owner's standing instruction of 2026-11-25).
6. **The rulings named for the owner's eye are approved, with comments' authors removed from the assignee suggestions.** R-4 (a priority's one written form), R-8 (an invalid file value shown empty with a note) and R-13 (emptying such a field does not remove it) stand as written. On R-6 the owner's caveat: agents comment on tickets under their own identities, set when Manyhands is initialized for the agent, so suggesting comments' authors would offer agents as assignees, against the rule that an assignee is a person. Assignee therefore suggests from loaded tickets' assignees and closers only (design R-6). Chosen over keeping comments' authors behind a filter on `manyhands.invalid`, which an agent's own identity need not match.
7. **The documents are approved and implementation is authorized**, as recommended: revision 6 (Cycle document `1c284e92`, design `e4e18c48`, plan `2d10205f`); the open questions answered as recommended (identities at `manyhands.invalid` left out of the assignee suggestions; the conflict view names the five keys in this Cycle; Task 0's further compile-only edits and version renumberings applied and logged without a stop, an edit that weakens an assertion still stopping); the named test edits E-1 to E-13; and subagent-driven execution, with Sonnet 5.5 at high effort as the implementer and the most capable model for the final review. This Cycle's implementation starts before Cycle 04's.

## Known Limits

- K-1: Queues from the repository's definitions are suggested once the later of this Cycle and Cycle 04 lands; until then, only loaded tickets' queues are (Exclusions).
- K-2: The desktop list neither orders nor filters by priority, and filters by one queue and one assignee (decisions 2 and 3). `ticket ready`, `ticket list --order priority` and the CLI's repeatable flags do the rest.
- K-3: Identities are suggested from loaded tickets' assignees and closers only (decision 6). A person who has only commented, or whom no loaded ticket names, is not offered until they are assigned to, or close, a loaded ticket; their identity can still be typed.
- K-4: Every draft this build writes is version 2. An older build lists it as saved by a newer Manyhands and offers only to export it as it is or discard it. A draft written before is read by both until this build writes it again.
- K-5: An invalid value in the file shows as empty with a note, since the library reads it as absent (design R-8); the item's source view shows the raw value.
- K-6: The sheet refuses a priority with a leading zero, such as `07`, which `--priority` accepts (design R-4).
- K-7: Values are compared exactly (Cycle 01 K-3): `Implementation` and `implementation` are two queues, and the suggestions and the queue menu show both.
- K-8: A version 1 draft whose base has no source, or a source that is not a readable ticket, keeps the three absent. Such a draft, in practice a new item's, has no observation, so the Drafts page lists it with its comparison, which shows a field the ticket has as the item's change; the item's value is the default, and choosing Mine removes it (design R-2).
- K-9: Emptying a field whose file value is invalid does not remove that value. Removing it takes a valid value saved and then cleared, an edit of the source, or `ticket save` with `null` (design R-13).

## Open Questions

None at this revision. The three open questions of revision 6 are answered as recommended (decision 7).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | Chips for the new fields | decision | When present, four chips (decision 1) | Owner, 2026-12-05; PRD `MH-FIELD-001` |
| Planning | One or several values per filter | decision | One (decision 2) | Owner, 2026-12-05 |
| Planning | RFC decision 21 and the desktop list | decision | The list's order stays; K-2 (decision 3) | Owner, 2026-12-05; RFC decision 21 |
| Planning | The priority's control | decision | A checked text field (decision 4) | Owner, 2026-12-05 |
| Planning | The draft file has never changed version and has no migration code | ruling | Version 2; version 1 read with the version 2 types and written back as version 2 (design Part A, R-2), as the D2 design's R7 fixed | `src/drafts/schema.rs:424-445`; D2 design `:160-166`, `:979` |
| Planning | Every "newer format" test uses version 2 | ruling | They move to version 3 (design E-3 to E-6) | `tests/drafts/format.rs:32-38`; `tests/drafts/access.rs:126-150`; `view/drafts_tests.rs:165` |
| Planning | A save is confirmed by reading back exactly the submitted fields | ruling | A priority has one written form (design R-4, K-6) | `model/drafts/save.rs:44-64` |
| Planning | The library reads an invalid value as absent | ruling | Shown empty with a note; never sent unless changed (design R-8, Part C) | `src/repository/read/dto.rs:570-573`; PRD `MH-FIELD-005` |
| Planning | The sheet has no comment list but the ticket's own | ruling | Comments' authors are the ticket's (design R-6, K-3); superseded by decision 6 | `model/item.rs:200-207` |
| Planning | vh-j39te shares the draft-file version change | settled | Whichever lands second takes the next version; a note at approval | the ticket; the Wave 07 document's Related tickets |
| Review round 1, source and feasibility | Revision 1 of the three documents | review | 1 Blocking (an E-1 site in `src/repository/context_retirement/acceptance_tests.rs`, outside the plan's paths), 6 Important, 9 Minor; each checked against the source; all applied in revision 2 | ticket comment `01M949CBBQV428X17MBNDFDKFW`; design E-1, E-10, E-11, Part A item 2, R-2, K-8 |
| Review round 1, contract and consistency | Revision 1 of the three documents | review | 3 Blocking (Cycle 04 landing first, the restore test, the review's handling of the three), 12 Important, 16 Minor; each checked against its authority; all applied in revision 2, four as open questions | ticket comment `01M949CBBQV428X17MBNDFDKFW`; design Parts G and I, E-12, E-13, D-3, D-5; Departures |
| Review round 1 | Cycle 04 may land first | settled | This Cycle then wires `declared_queue_names` (design Part I, R-12), as the ticket and Cycle 04's R-17 say | the ticket's Scope; Cycle 04 design `01M945PG5NWN0HHTX3QEBZ5SES` |
| Review round 1 | One priority parser for the library's export and the desktop | ruling | `drafts::priority_of` in the library (design Part A item 2) | AGENTS.md, Structure; `src/lib.rs:4` |
| Review round 1 | The factory's identities among the suggestions | open question 1 | Left out, as recommended | RFC decision 12 |
| Review round 1 | An invalid file value cannot be removed by emptying the field | decision | A known limit (K-9, R-13), approved (decision 6) | design Part C item 2 |
| Review round 1 | A version 1 draft of a ticket that gained a field opens the review | ruling | Superseded by round 2's row below | `src/drafts/compare.rs:252-290`; `model/review.rs:218-306` |
| Review round 2, scoped re-review with an adversarial angle | Revision 2 of the three documents | review | 0 Blocking, 2 Important, 10 Minor; each checked against the source; all applied in revision 3, not independently reviewed | ticket comment `01M949CBBQV428X17MBNDFDKFW` |
| Review round 2 | A version 1 draft of a ticket that already had a queue: listed current, then a review calling the queue the item's change, where Mine removes it | ruling | Migrated in memory from the draft's base source at decode, the D2 rule's "migrated in memory" (design Part A item 5, R-2); K-8 keeps only drafts with no readable source | `model/edit.rs:94-109`; `src/drafts/compare.rs:262-290`; `src/canonical.rs:518` |
| Review round 2 | Each Cycle checked for the other at a different point, so neither might wire the definitions' queues | settled | One rule: whichever closes second, checked immediately before each close (R-12); Cycle 04's session matched it | Cycle 04 design R-17; the two sessions, 2026-12-05 |
| Review round 3, scoped re-review of revision 3 | Revision 3's changes, the migration attacked | review | 0 Blocking, 1 Important (when the wiring runs if Cycle 04 is found merged early), 8 Minor; each checked against the source; all applied in revision 4, not independently reviewed | ticket comment `01M949CBBQV428X17MBNDFDKFW` |
| Review round 3 | A version 1 draft with no readable base source against the D2 design's R7 | ruling | Readable with the three absent, not a failed migration (Departures, K-8) | D2 design `:160-166`; `src/drafts/compare.rs:206-208` |
| Review round 1 | The conflict view shows `priority` raw | open question 2 | Named, as recommended (design Part G, E-12) | `model/conflict/names.rs:15-16`; `names_tests.rs:21` |
| Owner, rulings for their eye | R-4, R-6, R-8, R-13 | decision | Approved; comments' authors removed from the assignee suggestions, since agents comment under their own identities (decision 6) | Owner, 2026-12-05 |
| Approval | Revision 6, its rulings, the named edits and the execution method | decision | Approved as recommended (decision 7); revision 7's edits not independently reviewed | Owner, 2026-12-05 |
