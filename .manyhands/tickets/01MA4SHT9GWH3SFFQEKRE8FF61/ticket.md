---
slug: vh-ve2se
id: 01MA4SHT9GWH3SFFQEKRE8FF61
title: 'On GitHub''s Linux runner a desktop confirm test fails under nextest: focus is asserted while the close is in flight'
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:27:29Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) with the owner's go-ahead on 2026-12-18 (Cycle 03 decision 16), from its GitHub evidence runs on `775733e8`: Regression https://github.com/vhodges/manyhands/actions/runs/50295744610 and Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50295750329; details in Cycle 03's execution ledger (docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md, "Task 7: the results").

`desktop::view::lifecycle::confirm_tests::enter_confirms_esc_cancels_and_focus_returns` (`--bin manyhands`) failed in both Linux x86_64 jobs of those runs, each time at test 8,074 of 9,010, at `src/desktop/view/lifecycle/confirm_tests.rs:387` ("focus is back at the action"). It passed under `cargo test` on the same runner (Cycle 02's Build run 50184697828) and under nextest locally (32 threads).

Line 387 asserts focus straight after Escape, after Enter has sent the close, and before `shell.until_ended(sent[0], cx)` (`:388`): the close is still in flight. Under nextest each test is its own process on a 4-vCPU runner beside three others; the focus may move when the close's answer lands.

Expected: the test waits for what it asserts (the close's end, or focus settling) instead of assuming timing, and passes under the regression profile on GitHub. No retry entry was added: it failed two of two, so a retry is not likely to hide it, and AGENTS.md wants a ticket and the owner's OK first.

Related: vh-8wpw1 (73 macOS failures, filed from Cycle 02's Build run under cargo test) lists this same test failing on macOS, so the cause is probably timing in the test, not nextest; fixing one may fix both.