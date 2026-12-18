---
slug: vh-qg7ez
id: 01MA3A0JHEPW94WFSSKFHR6XRF
title: 'Area table: rows for the test fixtures and drafts'' unit tests that no row covers'
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Independent review round 1, finding 11 (Minor). Design Part E's table, now AGENTS.md's "The area's own tests", has no row for some paths; adding one would widen the approved table, so it is the owner's to decide.

Paths no row names: `tests/fixtures/editor/` (read by `src/desktop/model/editor_text_tests.rs`, the desktop's unit tests) and `tests/fixtures/drafts/` (read by `tests/drafts/format.rs` and `tests/drafts/access.rs`, so mostly covered by the "a target's own files under `tests/`" row, but not by drafts' unit tests in `src/drafts/store_tests.rs`). "When unsure, include it" covers them today.

Proposed rows: `tests/fixtures/editor/` runs the desktop row's tests (`--bin manyhands desktop::model::editor_text`); `tests/fixtures/drafts/` runs `--lib drafts::` and `drafts`. Check each filter with `--list`, as Wave 08 Cycle 02's Task 5a did.