---
slug: vh-648rh
id: 01MA3A05R0MGTGTSK57MVNYKGR
title: The desktop binary's tests do not compile on Windows
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-18T15:21:20Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Build (regression, all) run https://github.com/vhodges/manyhands/actions/runs/50184697828, job `x86_64-pc-windows-msvc`, on `93b96de4`. Build's old "Test the desktop" step never ran on Windows, so this was not seen before.

`cargo test --all-features --locked --no-fail-fast --target x86_64-pc-windows-msvc` stops at compilation, so no test of any target runs on Windows: `src/desktop/view/operations/retire_tests.rs:33` imports `FolderMode` and `superuser` from `crate::desktop::test_support::drafts`, which `src/desktop/test_support/drafts.rs:377` gates on `#[cfg(unix)]` (three E0432 errors, in the `manyhands` bin's test build).

Expected: the desktop tests compile on Windows (gate the tests that need those items on Unix, or give them a Windows form), and Build `suite=regression` on Windows then runs every target. Check with Build `suite=regression`, `platforms=x86_64-pc-windows-msvc` (the owner approves each dispatch); fixing the clippy errors of the Windows clippy ticket is needed for that run's desktop lint step, not for its tests.