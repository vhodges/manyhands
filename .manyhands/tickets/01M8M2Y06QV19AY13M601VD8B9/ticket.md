---
slug: vh-5qq1g
queue: implementation
priority: 19
worker: Hamilton <noreply@manyhands.invalid>
worker_since: 2026-12-14T16:27:07Z
id: 01M8M2Y06QV19AY13M601VD8B9
title: repo inspect lists the outstanding pull request links this clone has given
type: gap
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
Deferred from Wave 06 Cycle 06 (vh-p7st2, owner decision 1, 2026-11-29), which amends Wave 06 Cycle 04's decision 12 and K-10. The Pull-Request Mode RFC says the clone that gave a link keeps it in its registry "so that `repo inspect`, `ticket show`, `document show` and the desktop can offer it again". `ticket show` and `document show` give an item's link (`ItemDto.pull_request`), and Cycle 06 has the desktop offer it from the item. `repo inspect` does not list the outstanding links.

What is there, as of main `05b73b56`: the links are rows of `pull_request_links` (`src/repository/discovery.rs` about 2945), read only by the `pub(super)` per-item functions in `src/repository/pull_request_links.rs`. `show_item` (`src/repository/read/items.rs`) fills `pull_request` from them: null for a closed ticket (Cycle 05 decision 10) and for a document the main branch holds (Cycle 04 decision 3); a withdraw keeps its ticket's row, so a withdrawn ticket still gives its link.

To do: a `repo inspect` field that lists each item whose link is outstanding, by the same rule `show_item` uses, with the item's ID, kind and slug and its `{source, target, forge, url}`; its JSON schema, human output and golden; the skills' description of `repo inspect` (manyhands-finding-work, manyhands-repositories); and dated amendments to the RFC and Cycle 04's decision 12 and K-10. Planning decides whether a withdrawn ticket's kept link counts as outstanding, and whether the desktop's repository view shows the list.

Acceptance: a table-driven library unit test of the outstanding rule (a closing ticket, a withdrawn one, a closed one, a document promoted by pull request, one the main branch holds, one edited again after its merge); the `read_repository` integration target's `repo inspect` contract; one golden for the new field. No SSH case: nothing here depends on the transport.

Decided (owner, 2026-12-14): a withdrawn ticket's kept link counts as outstanding, by the same rule `show_item` uses. The desktop repository view does not show the list in this ticket: library, CLI, schema, golden and skills only; the desktop is a follow-up.
