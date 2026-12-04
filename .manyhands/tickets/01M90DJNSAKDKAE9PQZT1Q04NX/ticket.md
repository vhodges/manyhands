---
slug: vh-wahys
deps:
- 01M90D98FFCP5BR6S9QRAFWG80
id: 01M90DJNSAKDKAE9PQZT1Q04NX
title: Declare a repository's front-matter fields in config.toml
type: gap
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Follows vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`), which lets ticket and document create and save set free-form front-matter fields. Free-form keys leave each project to keep its own vocabulary by hand, and they drift: the documents on main already spell one status `review-ready` and `review_ready`, and another `in-progress` and `in progress`.

## Goal

A repository declares the extra front-matter fields its items use, per kind, in `.manyhands/config.toml`, and Manyhands uses the declarations where it writes and shows those fields. Declarations sit on top of free-form fields: an undeclared key is still accepted as vh-4wqvr allows.

## To decide in planning

- What a declaration holds: name, kind (ticket, document), value type, allowed values, a default on create, required or not.
- What a write that breaks a declaration answers, and what a read reports for a file edited by hand that breaks one (a problem on the item, or nothing).
- Whether `type` and `status` get declared vocabularies the same way (the charter says they can be configured per repository; Wave 03 excluded a custom status vocabulary).
- How the desktop uses declarations: typed inputs and choices in the details sheet (with vh-j39te, `01M5X0YK5JQSMEZH59K38X8458`).
- The RFC amendment to the canonical schema's Repository Configuration section, and how `repo inspect` reports declarations.

## Depends on

vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`).