---
slug: vh-5bqdq
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T00:00:31Z
id: 01MB220PBFJTYBZ0XFE0BFGZQC
title: A new document reads as needing repair until its first save when the primary holds a nonconforming file
type: defect
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
In the desktop, New document never opens its editor when the primary branch holds any file under `docs/` that is not a conforming managed document, even one plain Markdown file without front matter. The tab waits and nothing opens. This repository has 96 such files on main (90 plain Markdown files, 6 managed files with a missing field), so New document is broken here on current main. The new document also shows in the documents list's "Needs repair" group from Create until its first save.

Found by the nightly Regression run of 2026-12-29 (run 52532900629, main at fd734d79f), which failed two desktop tests; both fail the same way on main at 74de2d2b0, run here by exact name. Neither failed on an earlier night. Both come from vh-s6y31 (01M5B163PQTE9C1T6NMHATR3KX, closed 2026-12-28 15:27 UTC, after the last green night).

## The cause

The desktop's Create makes the new item's branch and worktree (its Create prepare) before the item's file exists, then reads the item. The editor opens only when that read answers `item_not_found`: `classify` (`src/drafts/compare.rs` 290) turns `item_not_found` into `NotCreated` for a new item's draft, and an entry with no fields into `Nonconforming`.

vh-s6y31 meant a context that never held its item to keep that answer: `never_held` in `src/repository/discovery.rs` (about 1341-1366) drops the entry's kind, so no read presents an item for it. But `never_held` also requires `kept.validation` and `source_problems` to be empty, which are the problems of every file in the worktree. The new branch is cut from the primary, so every nonconforming file on the primary is in the worktree, and its problem makes `never_held` false. The read then answers success with `context.kind` `invalid`, a `context_problem` (`item_missing`) and the inherited file's problems.

Reproduced with the CLI on main's build, in a scratch repository with its own data directory, by making `manyhands/document/<ULID>` from main and its worktree at `.manyhands/worktrees/<ULID>` by hand, then `index refresh`:

1. With only `docs/plain.md` (no front matter) on main: `document show` answers `success`, context kind `invalid`, problems `context_problem` and `missing_front_matter`, and `document list` lists the entry at `.manyhands/worktrees/<ULID>`.
2. With a managed `docs/marker.md` that has no `id` added: the same, with `missing_field` as well.
3. In a repository with no file under `docs/`: `document show` and `ticket show` answer `item_not_found`, as intended.
4. A `manyhands/ticket/<ULID>` context in the repository of case 1 answered `item_not_found`: only documents were seen affected. The builder confirms which kinds are.

## The failing tests

1. `desktop::view::editing_privacy_tests::sentinels_reach_no_surface_through_create_move_and_repair` waits 180 s for the edit editor after Create and fails with "the edit editor opened did not happen" (`src/desktop/view/harness.rs` 622). Its repository holds `docs/marker.md`, a managed file without an `id`. This is the defect above, and it passes again once it is fixed.
2. `desktop::view::create::tests::a_new_item_read_then_missing_shows_not_found` (`src/desktop/view/create_tests.rs` about 1268-1310) saves a new document, removes its file from the item's branch, and expects D1's "No item has that ID.". Under vh-s6y31's design that context once held its item, so it now reads as present and needing repair, and the desktop shows the recovery view: the design's intended answer (its goal 6). Its expectation is out of date: change it to assert the recovery view, and keep its other assertion (the draft no longer stands in).

## What to change

1. A context made for an item not saved yet reads as `item_not_found` whatever the rest of its worktree holds: a problem of a file that is not the item, such as one the primary's copy of the same file also has, does not make it need repair. The rule is the builder's to choose, with these limits: a context that ever held its item keeps vh-s6y31's answer, and a context whose own copy of the item is broken (a file with the item's ID that does not validate, two files with its ID) still needs repair. Say in the review-ready comment which rule you chose and why.
2. Update `a_new_item_read_then_missing_shows_not_found` as above.
3. Add a library unit test in discovery: a context made for an item not saved yet, cut from a primary that holds a plain Markdown file and a managed file with a missing field, reads as no entry, and `show_item` answers `item_not_found`. Put its variations (no other file, a plain file, a nonconforming managed file, the item's own broken file, a context that once held the item) in one table-driven test.
4. Check whether vh-s6y31's other uses of the never-held rule (its kindless invalid context, about `src/repository/discovery.rs` 6654) need the same change.

## Acceptance

1. Both failing tests pass, by exact name.
2. In a repository whose primary holds a plain Markdown file under `docs/`, a context made for a new document reads as `item_not_found` in `document show`, and `document list` does not list it.
3. vh-s6y31's cases still read as before: a context that held its item and lost it, and a broken copy of the item, read as present and needing repair.

## Tests

The rows of AGENTS.md's "The area's own tests" for each changed path: for `src/repository/discovery.rs`, `--lib repository::discovery` and `discovery_rebuild`; for `src/repository/read/`, its row; the two desktop tests by exact name and `--bin manyhands desktop::view::create` and `desktop::view::editing_privacy_tests`. Under "A changed answer", run by exact name each test that pins the `invalid` answer for a context that never held its item, if any (`git grep -n never_held src tests`).