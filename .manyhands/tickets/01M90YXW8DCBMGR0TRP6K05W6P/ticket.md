---
slug: vh-z9tge
id: 01M90YXW8DCBMGR0TRP6K05W6P
title: 'Implementation queues: PRD and RFC for the agent factory'
type: exploration
status: done
project: manyhands
team: core
closed_at: 2026-12-04T21:04:53Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Turn the approved [Implementation Queues design](../../../docs/research/implementation_queues.md) (document `01M7ZBC57ZWK73V9Q9RQTNS76E`, agreed and promoted 2026-12-04) into a PRD and an RFC for the owner's approval, then file the Wave and its Cycles from them.

The design replaces `scripts/ticket-loop` with an optional, configurable factory in Manyhands: queues, agents and workers, a dispatcher that holds the publishing key, three new ticket fields (`queue`, `priority`, `assignee`), and a workflow in which a person approves every change before a closer agent merges it. Its decision record (decisions 1 to 15) is the starting point; the PRD and RFC do not reopen it.

## Decided (owner, 2026-12-04)

- **A new PRD,** `docs/PRD/implementation-queues.md`, with its own requirement IDs. The MVP PRD gets a 0.9 changelog entry that moves its roadmap items for priority, assignee and resident automation to it.
- **One feature RFC,** in the shape of the Pull-Request Mode RFC: it amends the other RFCs where its sections say so, and the exact wording of those amendments is written at Cycle planning.
- **No migration for the new fields:** neither known deployment uses `queue`, `priority` or `assignee` as a front-matter key today, as far as the owner knows. None of this repository's tickets does either (checked 2026-12-04: the only extra keys in use are `wave` and `cycle`).
- **vh-0ry0a** (`01M6K42GPWY8GSCXX8MXXKE462`, agents under their own identities) is probably closed by the factory's per-worker data directory, clone and commit identity. The RFC confirms it.

## For the RFC to settle

- How the three official fields fit with vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`, free-form `metadata` input and `--metadata` filters) and vh-wahys (`01M90DJNSAKDKAE9PQZT1Q04NX`, declared fields in `config.toml`): the `metadata` patch refuses keys Manyhands owns.
- The items listed in the design's "Left to the PRD and RFC" section: the schema amendment and the worker-record field's name, file formats, command names, the name of `merge_ready`, and build output per worker.

## Checklist

- [x] PRD drafted, reviewed by a fresh reader, approved by the owner and promoted (`01M90ZWFGE80BXA859MT2YYMAG`, main `7c016c73`, 2026-12-04)
- [x] MVP PRD 0.9 changelog entry (main `1b026249`, 2026-12-04)
- [x] RFC drafted, checked against the code, reviewed, approved by the owner and promoted (`01M9151B5T59VSZP472PDP9VRH`, main `032c2ffc`, 2026-12-04; the owner's answers to its open questions also made PRD 0.2, main `2bb450ec`)
- [x] Wave document and Cycle tickets filed from the approved RFC (Wave 07, document `01M91C19HE0264MV1QH1CP7ZJ7`, unpromoted; Cycles vh-9h0d1, vh-s86v0, vh-fz92n, vh-r0fxr, vh-j4qek, vh-eqzn3, vh-pwd36, vh-pv168, 2026-12-04)
- [x] Reviewed and closed (approved by the owner, 2026-12-04)
