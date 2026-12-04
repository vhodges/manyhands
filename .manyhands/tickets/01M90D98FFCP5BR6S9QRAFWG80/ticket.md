---
slug: vh-4wqvr
id: 01M90D98FFCP5BR6S9QRAFWG80
title: Ticket and document create and save take project-defined front-matter fields
type: gap
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Different projects need different front matter on their items: a project might track `wave` and `cycle`, a priority, a component, an estimate or a reviewer. Today `ticket create`, `ticket save`, `document create` and `document save` accept only the keys Manyhands defines, so the only way to set a project's own key is to edit the file by hand outside Manyhands and save over it. 39 tickets in this repository already carry `wave` and 25 carry `cycle` that way, and reads already report them as `unknown_metadata`.

## Goal

Ticket and document create and save, in the library and the CLI, take extra front-matter fields: set one, change one, remove one, while every other key keeps its value and its place in the file.

## Scope

- **Library.** The ticket and document create and save requests carry extra front-matter fields, with patch semantics on save (a field left out stays as it is; a way to remove one). Keys Manyhands defines are refused as extra fields.
- **CLI.** The four input schemas and their CLI input structs accept the same fields; `ticket show` and `document show` report them.
- **Skills.** The tickets and documents skills document the new fields.

## Out of scope

- The desktop's details sheet editing and the drafts store: they stay in vh-j39te (`01M5X0YK5JQSMEZH59K38X8458`), which would then depend on this ticket.
- Identity, short codes, closure fields and relationship keys stay lifecycle-owned.

## To decide in planning

- Free-form extra keys, or keys a repository declares in its configuration (names, value types, allowed values, defaults).
- Which YAML value types an extra field may hold: strings only, or numbers, booleans, lists and maps too.
- Whether list reads filter by an extra field (as `ticket list --project` does today).
- Comments: whether they get the same, or stay out.