---
slug: vh-r0erf
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T23:36:19Z
id: 01MB3M6MRDK9Q913J1YCKW0RG2
title: 'Library data for Resolve conflict: each side''s author and time, and the merge base'
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The library gives the desktop neither side's author or time in a conflict, nor the merge base, which design `05` draws on the Resolve conflict sheet (frame 2g: "Yours · Vince Hodges · 15:36", "Jo's · Jo Smith · 15:21", "Keep Jo's", and `base 4e1a2c0` in the Git line). Wave 04 Cycle 05b (`01M7D7JK5MSY6J471JEKG3CZXR`) left them out, and the owner asked for this follow-up (05b decision 1, 2026-11-15). Wave 03 D5 R-27 recorded the missing base.

Split on 2026-12-30 from vh-nkp8c (`01M7FBRBN04QACSCZV6KX0WMR3`), which keeps the preview's line counts. Rechecked against main 56d59d7c3: none of it has been built.

## What is missing

- The remote conflict read, `ConflictDto` (`src/repository/remote/conflict_read.rs:136`; `schemas/v1/conflict.schema.json`), names each side's commit (`local_parent`, `incoming_parent`) and no author, time or base.
- The local sync inspection, `LocalContextSyncInspectionDto` (`src/repository/read/local_sync.rs:47`; `schemas/v1/local_context_sync_inspection.schema.json`), names `context_parent` and `primary_parent`, also with no author, time or base.
- The desktop's sheet reads "Keep theirs" and "Theirs", and its Git line names ours and theirs only (`src/desktop/view/conflict.rs`; `docs/design/05-sheets-and-dialogs.md`, "Resolve conflict sheet", "As built, Wave 04 Cycle 05b").

## Expected

- Both reads give, for each side of each conflicting path, who changed it and when: the author, as `Name <email>` as comment authors are given, and the commit time in UTC to the second, as `closed_at` is. Take them from the newest commit on that side, since the base, that changed the path; a side whose tip is a merge of the primary must not name the merge's author for a change it only brought in.
- Both reads give the merge base commit, or null when the sides have none.
- The CLI's JSON output, both schemas and the golden fixtures (`tests/fixtures/cli_v1/conflict_show_ok.json`, `tests/fixtures/read_v1/conflict_show_*.json`, `tests/fixtures/read_v1/local_context_sync_inspection.json`, `tests/fixtures/cli_v1/context_show_local.json`) change as an addition within v1, and `docs/RFC/cli-contract.md` says so.
- The desktop shows the names and local times in the column headers ("Yours · {name} · {time}", "{name}'s · {time}"), "Keep {name}'s", and `base {short oid}` in the Git line, as `05` 2g shows, and the "As built" note in `05` is updated. When both sides have the same author (one person on two machines), or a side has none, the sheet keeps today's words ("Keep theirs", "Theirs").

## Acceptance

- Library unit tests, in one table: two authors; a side whose tip is a merge of the primary; no merge base; both sides by the same author.
- `conflict show` and the local sync inspection carry the fields through the CLI's JSON, in the golden fixtures.
- Desktop model tests for the headers' names and times, "Keep {name}'s", the same-author fallback, and the base in the Git line.

## Testing

Per `AGENTS.md`'s test regime: the local CI tier, the area rows of every path the change touches (`src/repository/remote/` with the conflicts row's case filters `c4_conflict_read_` and `c4_resolution_` for `mutation_remote` and `c4_conflicts_` for `cli_remote`; `src/repository/read/`, `src/repository/local_sync/`, `schemas/`, `src/desktop/`), and, because the conflict's JSON changes, each test that names the changed output ("A changed answer").