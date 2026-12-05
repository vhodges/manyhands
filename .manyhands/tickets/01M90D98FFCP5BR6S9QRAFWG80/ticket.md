---
slug: vh-4wqvr
id: 01M90D98FFCP5BR6S9QRAFWG80
title: Ticket and document create and save take project-defined front-matter fields
type: gap
status: done
project: manyhands
team: core
closed_at: 2026-12-04T19:58:54Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Different projects need different front matter on their items: a project might track `wave` and `cycle`, a component, a customer or a reviewer. Today `ticket create`, `ticket save`, `document create` and `document save` accept only the keys Manyhands defines, so the only way to set a project's own key is to edit the file by hand outside Manyhands and save over it. 39 tickets in this repository already carry `wave` and 25 carry `cycle` that way, and reads already report them as `unknown_metadata`.

## Goal

Ticket and document create and save, and comment add, in the library and the CLI, take free-form extra front-matter fields: set one, change one, remove one, while every other key keeps its value and its place in the file. Lists filter by them and human `show` output prints them.

## Scope (owner decisions, 2026-12-04)

- **Free-form.** Any key Manyhands does not own may be set. Declaring a repository's fields in `.manyhands/config.toml` is vh-wahys (`01M90DJNSAKDKAE9PQZT1Q04NX`), which builds on this ticket.
- **Values.** Any JSON value (string, number, boolean, list, map), written as the matching YAML, so what a read reports in `unknown_metadata` can be sent back unchanged.
- **Input.** An optional `metadata` object on `ticket create`, `ticket save`, `document create`, `document save` and `comment add`, merged key by key: a key sent is set, null removes it on save, a key left out stays as it is. Create and add refuse null.
- **Refused keys.** The keys Manyhands owns for that kind of item, and any key starting with `manyhands_`, answer `invalid_input`.
- **Reads.** Human `ticket show` and `document show` print the extra fields. `ticket list`, `ready`, `blocked`, `plan` and `document list` take a repeatable `--metadata key=value` filter (or `--metadata key` for presence), every filter must match: a string matches equal text, a number or boolean its JSON spelling, a list any of its elements.
- **Skills and RFCs.** The tickets, documents, comments and finding-work skills, the CLI conventions reference and the affected RFCs describe the new input and filter.

## Out of scope

- The desktop's details sheet editing and the drafts store stay in vh-j39te (`01M5X0YK5JQSMEZH59K38X8458`), which depends on this ticket.
- Identity, short codes, closure fields and relationship keys stay lifecycle-owned.