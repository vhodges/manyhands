---
slug: vh-2cp89
id: 01MA3A0CB36MATQVKTK1697XA1
title: 'Build and Regression: skip the suite steps after a failed toolchain step'
type: task
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:29:07Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Independent review round 1, finding 5 (Minor), left for a ticket so that the two evidence runs tested the final `build.yml`.

In `.github/workflows/build.yml` every suite step runs under `if: ${{ !cancelled() && ... }}`, and so does `regression.yml`'s desktop release lint. If "Install the pinned Rust" or "Check the toolchain" fails, those steps still run, on whatever Rust the runner has installed. The job is red anyway, but the steps' results then come from the wrong toolchain.

Change: give the toolchain check `id: toolchain` and add `&& steps.toolchain.outcome == 'success'` to each suite step's condition, in Build and Regression alike, so a failing suite step still does not hide the next. Check with `nix run nixpkgs#actionlint` and one Build dispatch with the owner's approval.