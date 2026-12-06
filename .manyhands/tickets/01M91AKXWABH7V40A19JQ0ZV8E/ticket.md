---
slug: vh-s86v0
deps:
- 01M91AKV7NSDNE44YMYNP7WHWW
cycle: '02'
wave: '07'
id: 01M91AKXWABH7V40A19JQ0ZV8E
title: 'Wave 07 Cycle 02: Desktop: edit and filter queue, priority and assignee'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-06T15:53:09Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 02 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), section "Desktop"; decisions 1 and 3. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-FIELD-004` and `MH-FIELD-005` (desktop parts). Design ticket: vh-z9tge. Depends on Cycle 01.

Scope:

- The ticket details gain Queue, Priority and Assignee rows, edited like Project and Team. Priority is a number field.
- Suggestions: queues from loaded tickets and from the repository's workflow definition (if Cycle 04 has not landed yet, Cycle 04 adds that source); identities from loaded tickets' assignees and closers and from comments' authors.
- Worker and Since show read-only when present.
- The ticket list gains queue and assignee filters.
- The drafts store carries the three fields. The draft-file version change is the one vh-j39te (open) also needs: whichever lands second merges with the other.
- The desktop RFC amendment, with the Wave 03 D3 details-sheet design it points to.

Out of scope: CLI and library changes beyond what the desktop needs (Cycle 01), and the factory.

Acceptance: model tests for setting and clearing each field, a priority that is not a whole number refused before save, the suggestions, the two list filters, and drafts that keep the fields, including an older draft file read after the version change; the owner's on-screen check on a release build.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: desktop behaviour, not appearance, and only the fast tier.