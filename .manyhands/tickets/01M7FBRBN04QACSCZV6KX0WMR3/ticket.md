---
slug: vh-nkp8c
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T16:47:08Z
id: 01M7FBRBN04QACSCZV6KX0WMR3
title: 'Library data for the close and promote preview: line counts per changed file'
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The library gives the desktop no line counts for the files a ticket close or a document promotion will merge, which design `05` draws on each row of "Files that will be merged into main" (frame 2c: `+182 −12`). Wave 04 Cycle 05b (`01M7D7JK5MSY6J471JEKG3CZXR`) left them out, and the owner asked for this follow-up (05b decision 1, 2026-11-15). Wave 03 D5 R-3 and K-7 recorded the gap.

Split on 2026-12-30: this ticket keeps the line counts, and the conflict's authors, times and merge base moved to vh-r0erf (`01MB3M6MRDK9Q913J1YCKW0RG2`). Rechecked against main 56d59d7c3: none of it has been built.

## What is missing

- `LifecyclePathChangeDto` carries a path and a change kind only (`src/repository/mutation/dto.rs:385`), in the preview's `changes` (`dto.rs:425`).
- `changes` reads only `delta.status()` from `diff_tree_to_tree` (`src/repository/promotion/observe.rs:1336`), and a close lists the same changes (`src/repository/closure/mod.rs:321`).
- The desktop's Close ticket and Approve and merge dialog shows each file's change, path and tag, and the count of files in the heading only (`src/desktop/view/lifecycle/confirm.rs:620`; `docs/design/05-sheets-and-dialogs.md`, "Close ticket dialog", "As built, Wave 04 Cycle 05b").

## Expected

- Each path entry of a close or promote preview gains its added and removed line counts, from the same base-to-result diff the preview already lists. A binary file has none, and the contract says how that reads (for example both null).
- The counts follow from the trees the confirmation already binds. If the implementer finds that the digest must change too, the review-ready comment says why.
- `LifecyclePathChangeDto` is also the type of the `unheld` lists (`dto.rs:506, 2408`). Whether those entries carry counts is the implementer's call, said in the review-ready comment.
- The CLI's JSON output, `schemas/v1/lifecycle_preview.schema.json` and the golden fixtures change with the DTO, as an addition within v1, and `docs/RFC/cli-contract.md` says so.
- The desktop draws `+N −M` on each file row of both dialogs, as `05` 2c shows, and the "As built" note in `05` is updated.

## Acceptance

- Library unit tests, in one table: an added, a deleted, a modified and a binary file, and a type change.
- A close preview and a promote preview carry the counts through the CLI's JSON, in the golden fixtures.
- A desktop model test that a file row has the counts, and none for a binary file.

## Testing

Per `AGENTS.md`'s test regime: the local CI tier, the area rows of every path the change touches (`src/repository/promotion/`, `src/repository/closure/`, `src/repository/mutation/`, `schemas/`, `src/desktop/`), and, because the preview's JSON changes, each test that names the changed output ("A changed answer").

## Not included

Progress counts during a close ("Sending 3 saved changes…") and the key's name in a failure: 05b shows the stage's words and the library's message instead.