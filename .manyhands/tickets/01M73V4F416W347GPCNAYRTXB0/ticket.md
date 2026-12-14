---
slug: vh-xmza1
queue: implementation
priority: 15
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-14T16:49:35Z
id: 01M73V4F416W347GPCNAYRTXB0
title: Expose whether a pending retirement owes only its index hand-off
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The desktop offers Resume on a pending retirement row only when an in-flight entry names its operation, or when the library's "owes only its index hand-off" shape holds. That shape is a library-internal fact (`LocalRow::owes_only_its_hand_off`), so the desktop keeps a copy of the rule (`owes_only_hand_off`).

Follow-up from Wave 03 D6 (ticket `01M4CC0VN3VPVVQ3RNWJKXWEVX`); see its execution ledger (`docs/plans/2026-11-07-wave-03-desktop-06-polling-and-shutdown-execution.md`) and design Known Limits. Filed on the owner's approval, 2026-11-10. Task 12a; design E4 and Known Limit K-27.

## Evidence

- The D6 reviewer checked that the two rules select the same rows today. Nothing keeps them equal if the library's rule changes.

## Expected

- The library's operation output states whether a pending local row owes only its index hand-off, so the desktop reads it instead of re-deriving it.

## Acceptance

- A library test of the new output field for a retirement that owes only its hand-off and one that owes more.
- The desktop's copy of the rule is deleted in a desktop follow-up, with its tests reading the field.

Decided (owner, 2026-12-14): the field is `owes_only_index_hand_off`, a boolean, an additive v1 JSON field noted in the CLI contract RFC. The desktop's copy of the rule is deleted in this ticket too, with its tests reading the field, instead of in a desktop follow-up.
