---
id: 01M91FPHCKQM6MVAS5NRE3A181
title: 'Wave 07 Cycle 01: Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 01: Ticket Fields

Ticket: vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`), branch `manyhands/ticket/01M91AKV7NSDNE44YMYNP7WHWW`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 01 design](../plans/2026-12-04-wave-07-cycle-01-ticket-fields-design.md). Plan: [Cycle 01 implementation plan](../plans/2026-12-04-wave-07-cycle-01-ticket-fields-implementation.md).

Status: **draft**, revision 2, 2026-12-04. Not independently reviewed. Nothing has been built or run for it.

Revision history:

- Revision 1 (`f5bde8bf`): first draft, after the owner's decisions 1 to 4 on the outline presented in chat, written before the design and the plan at the owner's request.
- Revision 2: links the design and the plan, which were written next ("proceed", 2026-12-04).

## Purpose And Authority

This is the first Cycle of Wave 07. It gives tickets the three fields people set to steer the factory, `queue`, `priority` and `assignee`, and the two keys of the worker record that the dispatcher will write, `worker` and `worker_since`. It reads the five keys as the relationship keys are read, so a bad value is a problem on a ticket that stays readable; makes them keys Manyhands owns; lets `ticket create` and `ticket save` set and clear the three fields people set; indexes all five; filters the ticket views by them with "any of" lists; orders ready and blocked work, and each batch of the plan, by priority and then oldest first; and shows them in `ticket show`. Cycles 02, 04 and 05 build on it: the desktop's rows and filters, agents' conditions over this Cycle's filter type, and the guard's checks of the fields. A repository that uses none of the keys sees only the new order of ready and blocked work, the new meaning of a repeated field flag, five null fields in each item's JSON and three new lines in human `show`.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`: sections "Ticket fields", "Registry and index", "Skills and documents" (the tickets and finding-work skills) and "Testing"; decisions 1, 2, 3 and 21.
2. The [Implementation Queues PRD](../PRD/implementation-queues.md) 0.2, approved 2026-12-04: `MH-FIELD-001` to `MH-FIELD-005` (their command-line and index parts) and `MH-FACTORY-001`.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The documents this Cycle amends, as vh-4wqvr (front-matter metadata) amended them: the [canonical content schema](../RFC/canonical-content-and-comment-schema.md), the [index RFC](../RFC/repository-index-persistence-and-refresh.md), the [CLI contract](../RFC/cli-contract.md) and the [ticket relationships RFC](../RFC/ticket-relationships-and-short-codes.md); and vh-4wqvr's [design](../plans/2026-12-04-front-matter-metadata-design.md), whose owned-key table, digest rule (its R-2) and `--metadata` filter this Cycle extends.

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC and PRD approved and on main | RFC `032c2ffc`, PRD 0.2 `2bb450ec`, both 2026-12-04 |
| Ticket branch holds current main | `origin/main` `cb3721d7` merged at `9abc4f72` (merged, not rebased; published) |
| Dependency | vh-4wqvr (front-matter metadata): closed and merged at `7b98400c`, 2026-12-04 |
| Running in parallel | Cycle 03, vh-fz92n (`01M91AM0JEM7MB1FCV6CQ8P1WB`, local-only registrations), in another session: its branch holds a ticket checkpoint and a merge of main (`ef83bebd`), no code |
| Related open tickets | vh-wahys (declared fields, `01M90DJNSAKDKAE9PQZT1Q04NX`): a ticket checkpoint only. vh-j39te (details-sheet fields, `01M5X0YK5JQSMEZH59K38X8458`): ticket checkpoints only |
| Other branches touching this Cycle's files | none at `cb3721d7`: no `manyhands/ticket/*` branch differs from main under `src/`, `schemas/`, `docs/RFC/`, `skills/` or `.agents/skills/` |
| Tickets already using the five keys | none on main or in any worktree at `cb3721d7` |

## Scope

1. **Reading the five keys:** each read from the front-matter mapping, where it stays; its valid form; one problem code for each of `queue`, `priority` and `assignee`, and one for the worker record; the keys kept out of `unknown_metadata`.
2. **Owned keys:** the five join the ticket's owned keys, so the `metadata` patch and the `--metadata` filter refuse them.
3. **Writing:** `queue`, `priority` and `assignee` in `ticket create` and `ticket save`, with `null` clearing on save, their input schemas, and the request digest that gains each only when present.
4. **The index:** five columns on `discovered_items`, added by the item-read migration, which marks the index for refresh; the four problems stored with the item.
5. **Filters:** `--team`, `--queue`, `--assignee` and `--priority` on `ticket list`, `ready`, `blocked` and `plan`; every field flag repeatable as "any of"; `--no-queue` and `--no-assignee`; one library filter type, which Cycle 04's agent conditions reuse.
6. **Order** (RFC decision 21, decision 1): ready and blocked work and each batch of the plan by priority, then ULID; `ticket list --order`.
7. **Output:** the five fields in every item's JSON and in the item schema, and in human `show`.
8. **Documents:** the amendments to the canonical content schema, the index RFC, the CLI contract and the ticket relationships RFC; the tickets and finding-work skills in both skill trees; the Wave 07 document's Cycle 01 boxes.

## Explicit Exclusions And Downstream Obligations

- **The desktop** (Cycle 02). The desktop's "Other fields" lists `unknown_metadata`, so from this Cycle until Cycle 02 it shows none of the five fields (decision 3, K-1). Code under `src/desktop/` changes only where a new field of a library type must be named for it to compile, with no change in behaviour.
- **Definitions and agents' conditions** (Cycle 04): they reuse this Cycle's filter type; nothing here parses a definition.
- **The worker record's writer** (Cycle 06): no input writes `worker` or `worker_since`, and both are refused as inputs. **The guard** (Cycle 05) checks the fields; this Cycle only reads them.
- **"Not taken by any agent until it is fixed"** (`MH-FIELD-005`): the dispatcher's rule (Cycle 06). This Cycle reports the problem that rule reads.
- **Queue views across repositories** (`queue list`, `queue show`): Cycle 04.
- **Ranges and other orders:** no priority range filter, no `--no-priority`, and no `--order` on `ready`, `blocked` or `plan`.
- **vh-wahys** (declared fields): whichever of it and this Cycle lands second makes sure a declared field cannot redeclare one of the five keys. vh-wahys has no code at `cb3721d7`, so this Cycle is likely to land first and leaves that ticket a note at approval.
- **No SSH-harness case:** the transport does not change. Because the change reaches `src/repository/mutation/`, AGENTS.md's table adds the `mutation_remote` target to the local gate, run once at review-ready.
- **The skills' minimum CLI version** is raised at release, not here (vh-4wqvr's R-18).

## Departures From The RFC And Earlier Cycles

- The RFC's "the item schema gains them as optional fields": the five are required and nullable in `schemas/v1/item.schema.json`, as every other item field is, because the CLI contract says each version 1 output schema "requires all its properties" (`docs/RFC/cli-contract.md:1119`). Each item always carries the five, null when absent.
- The RFC's "one code per key" with four codes: `invalid_worker` covers both keys of the worker record, which is valid only as a pair (decision 2).
- The RFC's order for "ready work" also orders `ticket blocked` (decision 1), which shares ready's query (`ticket_readiness`, `src/repository/read/graph.rs:1086`).
- The RFC's "every field flag becomes repeatable": `--slug` and `--closure` keep one value. They are not field conditions, and agents' conditions (RFC "Definitions") do not use them.
- The ticket relationships RFC's "by the ticket list ordering unless the query defines its own": ready and blocked now define their own.
- The CLI contract's "`--metadata` … is the one repeatable option": the field flags repeat too, with "any of" where `--metadata` keeps "every one must match". Today a repeated flag keeps its last value (`src/bin/manyhands-cli/parse.rs:59`, pinned by `repeated_flags_and_values_keep_the_last_value`, `parse_tests.rs:330`); a repeated field flag now widens the match.
- vh-4wqvr left `priority` as a project-defined key in existing fixtures and goldens "for the work that makes them standard" (its execution ledger, Task 10): here the fixture's `priority: 2` becomes the field.

## Required Contract

1. **Reading.** A ticket's `queue`, `priority`, `assignee`, `worker` and `worker_since` are read from its front matter, where they stay, as `slug`, `parent` and `deps` are. A key that is absent or `null` is absent and reports nothing. A value of the wrong type or form reads as absent and adds one problem to the ticket, which stays conforming and keeps its ID, title, other fields and relationships. The problem names its code and holds no text from the file.

| Key | Valid value | Otherwise |
| --- | --- | --- |
| `queue` | a non-empty string without control characters | `invalid_queue` |
| `priority` | a YAML integer from 0 to 2147483647; smaller is more urgent | `invalid_priority`, for example a quoted `"1"`, `01` (which YAML reads as a string), `1.0`, `true`, `-1` or `2147483648` |
| `assignee` | an identity | `invalid_assignee` |
| `worker` and `worker_since` | both present: `worker` an identity, `worker_since` a UTC time in the form `closed_at` takes (an RFC 3339 string whose offset is UTC) | `invalid_worker`, once, when either is invalid or one is present without the other; both then read as absent (decision 2) |

An identity is `Name <address>`: a name, one space and an address in angle brackets. The name and the address are each non-empty and hold no `<`, `>`, control character, or leading or trailing whitespace; the address holds exactly one `@`; the whole is at most 256 bytes. These are the rules comment authors already meet, with the RFC's single `@`.

2. **Owned keys.** For a ticket, the five keys are Manyhands' own. A `metadata` patch on `ticket create` or `ticket save` that names one is refused with `invalid_input` and writes nothing; `--metadata` naming one is a `usage_error`; none appears in a ticket's `unknown_metadata`. For a document and a comment they stay project-defined keys.

3. **Writing.** `ticket create` takes optional `queue` (a string), `priority` (an integer) and `assignee` (a string). `ticket save` takes each as a value or `null`: a key left out is unchanged, `null` removes it, and a value sets it. A value outside clause 1's forms, `null` on create, a `priority` that is not a JSON integer, and `worker` or `worker_since` as an input are each `invalid_input`, and nothing is written. A key that is set again keeps its place in the file; a new one is placed as a new `deps` or `parent` is placed today, before any key the same request's `metadata` adds. A save that leaves a key out keeps its value as written, valid or not: nothing is silently corrected (`MH-FIELD-005`). Each of the three joins the request's digest only when the request carries it, so a request recorded before this Cycle replays its stored answer; the same request ID with another value answers `request_mismatch`.

4. **Index.** The index holds the five values as clause 1 reads them, and the four problems. The first command of a build with this Cycle on an existing index adds them and marks the index for refresh, so lists show the fields of tickets indexed before. `ticket show` reads the fields from the ticket's file.

5. **Filters.** `ticket list`, `ticket ready`, `ticket blocked` and `ticket plan` take `--status`, `--type`, `--project`, `--team`, `--queue`, `--assignee` and `--priority`, each repeatable. A flag given more than once matches a ticket whose value is any of those given; different flags must all match. Values are compared exactly and case-sensitively, as `--status` is today. `--priority` takes an integer from 0 to 2147483647, otherwise `usage_error`. `--no-queue` and `--no-assignee` select tickets without one; given with `--queue` or `--assignee` respectively, they are a `usage_error` (decision 4). A field that reads as absent under clause 1 counts as absent here. `--metadata` keeps its rule that every one given must match; `--slug` and `--closure` take one value, as today. As today, a filter chooses which tickets are returned and never decides readiness or the plan's batch numbers. `ticket critical-path` takes no filter.

6. **Order.** `ticket ready` and `ticket blocked` list tickets by priority, smallest first, with tickets without a priority after every ticket with one, and then by ID, which is creation order, oldest first, in every repository (RFC decision 21, decision 1). The tickets in each batch of `ticket plan` are in the same order; the batches and their numbers do not change, and the unplannable tickets stay in ID order. `ticket list` takes `--order changed`, the default and today's order (latest change first, then ID), or `--order priority`, this clause's order; in either, nonconforming entries follow the tickets as today. `ticket list --ready` and `--blocked` take the order `--order` gives. `ticket critical-path` is unchanged.

7. **Output.** Every item in every JSON read has `queue`, `priority` (an integer), `assignee`, `worker` and `worker_since` (in `closed_at`'s output format), each null when absent and always null for a document; the item schema requires the five and allows null. Human `ticket show` and `document show` print `Queue:`, `Priority:` and `Assignee:` after `Team:`, with `-` when absent, as `Project:` and `Team:` are printed; then `Worker:` and `Worker since:` when the ticket has a worker record; then the `Metadata:` lines. Human list lines do not change.

8. **Nothing else changes.** A repository whose tickets carry none of the five keys answers every command as before, except for the order of `ticket ready` and `ticket blocked` (clause 6), the meaning of a repeated field flag (clause 5), and the five null fields and three human lines of clause 7.

9. **Documents.** The canonical content schema, the index RFC, the CLI contract and the ticket relationships RFC say what clauses 1 to 8 say. The `manyhands-tickets` and `manyhands-finding-work` skills, in both `skills/` and `.agents/skills/`, describe the fields, the inputs, the flags and the order. The Wave 07 document's Cycle 01 boxes are ticked as each lands.

## Acceptance And Exit Evidence

| # | Contract | Proof | Status |
| --- | --- | --- | --- |
| A1 | 1 | One table-driven library test of the reader: a row per form in clause 1's table, valid and not, for each key, including 0 and 2147483647, a quoted priority, a float, a negative and a too-large priority, an empty queue, an identity without `@`, with two and with surrounding whitespace, `worker` without `worker_since` and the reverse, a `worker_since` that is not UTC, and `null` | planned |
| A2 | 1, 4 | A ticket with a bad value in each key, listed and shown: conforming, its ID, title and other fields intact, the field null, its problem in `problems` of list and show, as a relationship problem is (`index status` reads the file-level problems only, so it lists neither) | planned |
| A3 | 2 | The `metadata` patch refuses each of the five keys for a ticket and accepts them for a document (the existing refusal table); `--metadata` naming each is a `usage_error` (the existing CLI row); a ticket's `unknown_metadata` holds none of them | planned |
| A4 | 3 | CLI contract rows: create with the three; save setting, clearing and leaving each; each refused input; a set key keeping its place and a new one placed; a bad value kept by a save that leaves it out | planned |
| A5 | 3 | The pinned digests of requests without the new fields are unchanged; a request that carries a field replays its stored answer, and the same request ID with another value is `request_mismatch` | planned |
| A6 | 4 | The item-read migration on an index without the five columns adds them and marks the index for refresh (the existing migration test); a list after the refresh carries the fields | planned |
| A7 | 5 | One library table of the filter: "any of" within a flag, every flag across, exact comparison, `--no-queue` and `--no-assignee`, a field with a problem counting as absent; CLI rows for the repeated flags on each of the four commands, the two conflicts and a bad `--priority` | planned |
| A8 | 6 | One library table of the order: ready and blocked in a repository without priorities are oldest first, and with priorities by priority then ID; a plan batch's order; `ticket list --order priority` and the default; the critical path unchanged | planned |
| A9 | 7 | The item schema and the goldens of every item read, regenerated, with the contract fixture's ticket carrying priority 2; one human `ticket show` test of the new lines and their place | planned |
| A10 | 8, 9 | The amended documents and both skill trees; the skill tests over the catalogued flags and the JSON examples; the static gates; the fast tier and `mutation_remote` once at review-ready | planned |

## Product-Owner Decisions

Decisions 1 to 5 are of 2026-12-04. Decisions 1 to 4 answer the questions asked on the outline presented in chat before drafting.

1. **Blocked work is in the same order as ready work.** `ticket ready` and `ticket blocked`, one library query, both list tickets by priority and then ID. Chosen over keeping blocked newest first, which would sort the two halves of one query differently.
2. **The worker record has one problem code and is valid only as a pair.** `invalid_worker` reports a bad `worker`, a bad `worker_since`, or one without the other, and both then read as absent, as `closed_at` and `closed_by` must come together. Chosen over a fifth code, `invalid_worker_since`, which would let half a record read as present.
3. **The desktop's gap until Cycle 02 is accepted.** From this Cycle until Cycle 02 the desktop shows none of the five fields (K-1). No ticket uses them yet, and Cycle 02 follows. Chosen over listing them read-only under "Other fields" in this Cycle, which adds desktop code and a desktop test.
4. **`--queue` with `--no-queue`, and `--assignee` with `--no-assignee`, are a `usage_error`,** as `--ready` with `--blocked` is. Chosen over reading them as a union, which would make `--no-queue` the one flag that widens a match.
5. **Managed documents.** The Cycle document, the design and the plan are authored as Manyhands managed documents and published with `item sync`, so the owner reviews them in the desktop; the execution ledger stays on the ticket branch (the owner's standing instruction of 2026-11-25).

## Known Limits

- K-1: Until Cycle 02 the desktop shows none of the five fields (decision 3). Its saves keep them in the file as they are.
- K-2: YAML reads `+1`, `0x1` and `0o1` as the integer 1, so each is a valid priority. The file keeps the form it was written in until a save sets the key.
- K-3: Values are compared exactly: `Implementation` and `implementation` are two queues, and a queue with a leading or trailing space is another queue again, since the RFC's form for a queue has no rule about spaces.
- K-4: An identity is checked for its form only. Nothing checks that its address reaches anyone or that it names a person who has worked on the repository.

## Open Questions

None at this revision. The rulings for the owner's eye are in the design: R-3 (the priority's forms), R-4 (the identity), R-11 (the filter type), R-15 (the item's fields) and R-16 (human `show`).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | `ticket blocked` shares ready's query, and decision 21 names only ready work | decision | The same order (decision 1) | Owner, 2026-12-04; `src/repository/read/graph.rs:1086` |
| Planning | The RFC names four problem codes for five keys | decision | `invalid_worker` for the record, as a pair (decision 2) | Owner, 2026-12-04; RFC "Ticket fields" |
| Planning | The desktop's "Other fields" reads `unknown_metadata` | decision | The gap is accepted until Cycle 02 (decision 3, K-1) | Owner, 2026-12-04; `src/desktop/view/item/sheet.rs:392-398` |
| Planning | `--queue` with `--no-queue` | decision | `usage_error` (decision 4) | Owner, 2026-12-04 |
| Planning | The RFC's "optional fields" against the CLI contract's closed output schemas | ruling | Required and nullable (Departures) | `docs/RFC/cli-contract.md:1119`; `schemas/v1/item.schema.json:7` |
| Planning | A repeated flag keeps its last value today rather than being refused | settled | Field flags repeat as "any of"; `--slug` and `--closure` keep one value (clause 5) | `src/bin/manyhands-cli/parse.rs:59`, `:98-103`; `parse_tests.rs:330` |
| Planning | Existing fixtures and goldens use `priority: 2` as a project-defined key | ruling | It becomes the field; the plan names each test edit | `tests/support/items.rs:287`; vh-4wqvr's execution ledger, Task 10 |
| Planning | Cycle 03 runs in parallel in another session | settled | No code on its branch at `cb3721d7`; whichever lands second merges main | `ef83bebd` |
| Planning | The change reaches `src/repository/mutation/` | settled | `mutation_remote` joins the local gate, once at review-ready | AGENTS.md, local test gate table |
