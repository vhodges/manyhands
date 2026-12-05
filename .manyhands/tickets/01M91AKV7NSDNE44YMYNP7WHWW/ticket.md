---
slug: vh-9h0d1
cycle: '01'
wave: '07'
id: 01M91AKV7NSDNE44YMYNP7WHWW
title: 'Wave 07 Cycle 01: Ticket fields: queue, priority, assignee and the worker record'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-05T14:15:56Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 01 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), sections "Ticket fields" and "Registry and index" (the item columns and problems); decisions 1, 2, 3 and 21. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-FIELD-001` to `MH-FIELD-005` (CLI and index parts) and `MH-FACTORY-001`. Design ticket: vh-z9tge. Builds on vh-4wqvr (closed). Cycles 02, 04 and 05 depend on it.

Scope:

- The five keys `queue`, `priority`, `assignee`, `worker` and `worker_since` are read from the front-matter mapping as `slug`, `parent` and `deps` are. A wrong type or form is a per-item problem (`invalid_queue`, `invalid_priority`, `invalid_assignee`, `invalid_worker`): the ticket stays readable and the field reads as absent. A string `priority` such as `"1"` is a problem. `assignee` gets a new parser, stricter than `closed_by`'s.
- The five keys join the keys Manyhands owns (`TICKET_KEYS` in `src/canonical/metadata.rs`), so vh-4wqvr's `metadata` patch and `--metadata` filter refuse them.
- `ticket create` and `ticket save` take `queue`, `priority` and `assignee`; on save `null` clears one. They join the request digest only when present, so earlier requests still replay. The writer keeps each key's place in the file. `worker` and `worker_since` are not CLI inputs.
- Five columns on `discovered_items` through the item-read migration, which marks the index for refresh, and the four problem codes.
- `ticket list`, `ready`, `blocked` and `plan` gain `--queue`, `--assignee`, `--team` and `--priority`; every field flag becomes repeatable, meaning "any of"; `--no-queue` and `--no-assignee`. One library filter type, which Cycle 04's agent conditions reuse.
- Order (decision 21): ready work and each batch of the plan sort by priority (tickets without one last), then by ULID, in every repository. `ticket list --order priority`; the default list order and `critical-path` are unchanged.
- `ticket show`, human and JSON, gives the five fields; the item schema gains them as optional fields.
- The amendments this needs to the canonical content schema, the index RFC, the CLI contract and the ticket relationships RFC (its ready ordering), and the tickets and finding-work skills.

Out of scope: the desktop (Cycle 02), definitions and agents' conditions (Cycle 04), and the dispatcher writing the worker record (Cycle 06). vh-wahys (declared fields) is separate: whichever of it and this Cycle lands second makes sure a declared field cannot redeclare one of the five keys.

Acceptance: a table-driven parser test per key (a string priority, a negative or too large priority, an empty queue, a malformed assignee, a bad `worker_since`); a ticket with a bad value stays readable and lists its problem; `metadata` refuses each of the five keys; `ticket ready` in a repository without priorities lists oldest first; a request recorded before this Cycle still replays; CLI contract rows for the new inputs, flags and problems.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first, a local remote for CLI contracts, and no SSH case, since the transport does not change.