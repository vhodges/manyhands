---
slug: vh-j4qek
deps:
- 01M91AKV7NSDNE44YMYNP7WHWW
- 01M91AM397WJBTKNPQ4TMS3ZZ5
cycle: '05'
wave: '07'
id: 01M91AM5Y32PZEESZFJ7P4NAG4
title: 'Wave 07 Cycle 05: The guard and the approval check'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-07T21:06:36Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 05 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), sections "The guard" and "The approval check"; decisions 7, 8, 12, 13 and 17, and PRD decision 1. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-DISPATCH-003`, `MH-DISPATCH-004`, `MH-WORKFLOW-002` and `MH-TRUST-001`. Design ticket: vh-z9tge. Depends on Cycles 01 and 04. Cycle 06 depends on it.

Scope, library only:

- The guard's rules 1 to 7 over a repository, given S (the branch commit the worker was given), T (the worker's tip), P (the published primary) and the published refs. A refusal names the rule and the path or commit.
- The repository checks the guard relies on: no grafts, shallow history, replace refs or alternates, and a refusal on any missing object.
- The approval check's steps 1 to 5, given T and P, with the first-seen order and the store's records as inputs (the store itself is Cycle 06's). A void or missing approval gives the reason.
- The identity rule: an author at `manyhands.invalid` is never a person.

Out of scope: the dispatcher calling them, the exchange and the quarantine refs (Cycle 06).

Acceptance: table-driven tests over local `git2` repositories, one row per rule and one per attack in the RFC's Testing section: an "ours" merge, a merge of an old commit restoring a reserved status, a deleted comment, a forged comment author, a hand-built merge tree, an octopus merge, a parent from another ticket's branch, a case-folded path, a non-regular `ticket.md`, a planted ticket on the assigned branch, a person's revocation. Also: a document edited on the ticket's branch is allowed (decision 17), and `.gitattributes` and `.gitmodules` are refused. A security-focused review of the code before review-ready, since the guard is the boundary.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library unit tests only.