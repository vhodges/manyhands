---
slug: vh-fq505
id: 01MA39ZS4FVKSDCKSP1RZV1Z4B
title: 'Clippy fails on macOS: two lint errors in the factory''s tests'
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:26:38Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Build (ci, all) run https://github.com/vhodges/manyhands/actions/runs/50184686463, job `aarch64-apple-darwin`, on `93b96de4`.

`cargo clippy --all-targets --all-features --locked --target aarch64-apple-darwin -- -D warnings` fails on the library's tests with two errors: `unused_mut` at `src/factory/config_tests.rs:1708` (`let mut rows`) and dead code `MissingTool::find_on` at `src/factory/sandbox.rs:53`. Both are code that only Linux uses. `e2e` and the desktop release lint pass on macOS.

Expected: the command passes on macOS, with the code gated to Linux rather than the lints allowed wholesale. Check with Build `suite=ci`, `platforms=aarch64-apple-darwin` (the owner approves each dispatch). Windows has the same `find_on` error among its own (a ticket of its own).