---
slug: vh-8ntfh
id: 01MA39ZZCB5C87J410J1F0J6V0
title: On Windows the e2e collaborator journey's retirement is refused
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:25:00Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Build (ci, all) run https://github.com/vhodges/manyhands/actions/runs/50184686463, job `x86_64-pc-windows-msvc`, on `93b96de4`. That Cycle's decision 13 makes an `e2e` failure outside Linux a follow-on ticket against `e2e`.

`cargo test --locked --target x86_64-pc-windows-msvc --test e2e`: 4 of 5 journeys pass; `collaborator::two_clones_share_and_retire` fails at `tests/e2e/collaborator.rs:112`. After A closes the ticket and B's plain poll reads it `closed`, B's `poll once --retire-completed` answers `ok`, `completion` `completed`, but its one retirement is `state` `refused`, `code` `recovery_required`, with `worktree_removal` `none` and `branch_removal` `none`, `materialization_settled` false.

Find whether this is the product (a Windows-only refusal of a context retirement, for example a file still open in the worktree) or the journey (something the test leaves open on Windows), and fix that one. Expected: the journey passes on Windows. Check with Build `suite=ci`, `platforms=x86_64-pc-windows-msvc` (the owner approves each dispatch); the job log holds the poll's whole JSON answer.