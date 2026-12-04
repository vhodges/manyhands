---
slug: vh-j39te
deps:
- 01M4CC0VN0MFTGKQ4HGTTC5H63
- 01M90D98FFCP5BR6S9QRAFWG80
id: 01M5X0YK5JQSMEZH59K38X8458
title: Edit other front-matter fields in the details sheet
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Let people edit a document's status, date and author, and a ticket's other front-matter fields, in the desktop's details sheet.

Follow-up from Wave 03 D3, product-owner decision 14 (2026-10-26). D3 shows these keys read-only: no save input or draft carries them today.

## Scope

- **Drafts.** `DraftFields` holds them, in a new draft-file version, with a migration that keeps the original file when it fails (desktop RFC).
- **Desktop.** The details sheet's Status, Date and Author rows, and Other fields with "+ Add field", become editable while editing. Date uses the Kit's date picker. Saves and creates send the changes through the library's `metadata` patch from vh-4wqvr.

Note (2026-12-04): the drafts store has no migration mechanism yet. `src/drafts/schema.rs` reads a version above 1 as a newer format and any other version as damaged, and `tests/fixtures/drafts/v2-ticket.json` is the newer-format test case, so a version bump reworks those tests.

## Moved to vh-4wqvr

The library and CLI parts of this ticket's original scope moved to vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`, owner decision 2026-12-04): create and save carry a `metadata` patch of extra front-matter keys, refuse the keys Manyhands owns, and keep every other key's value and place, and `ticket save` and `document save` accept the same through the CLI.

## Out of scope

Identity, short codes, closure fields and relationship keys stay lifecycle-owned. No change to how unknown values are preserved on load.

## Depends on

- D3 (`01M4CC0VN0MFTGKQ4HGTTC5H63`), whose details sheet this extends.
- vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`), which adds the library and CLI writes the sheet uses.