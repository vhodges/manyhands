# Wave 08 Cycle 04 Execution Ledger: The Regression Suite Passes On Every Platform

Ticket: vh-bj81s (`01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), branch `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Cycle document: [Cycle 04](../Cycles/wave-08-cycle-04-platform-failures.md). Design: [Cycle 04 design](2026-12-19-wave-08-cycle-04-platform-failures-design.md). Plan: [Cycle 04 implementation plan](2026-12-19-wave-08-cycle-04-platform-failures-implementation.md).

Approved 2026-12-19 (Cycle decision 18): revision 4, execution subagent-driven (implementers on Sonnet 5.5 high; the session as controller for the dispatches, this ledger and runs A and B); implementation authorized. Documents promoted to main at `e3e1745a`.

## Baseline (Task 0)

- Base: main `e3e1745a` merged into the branch by Manyhands at `010fd64b` (a merge, never a rebase). Since the planning base `6921dafe`, main changed only `docs/` and `.manyhands/`; the branch's own code changes are the Build change (`f3944d5a`, `012670a4`) and its AGENTS.md lines. So the citations the three review rounds checked against `6921dafe` stand; no correction C-n.
- Inventory: Build run 50331970003 (all platforms, `f3944d5a`): macOS 75 failures, Linux aarch64 3, Linux x86_64 cut off at 8,016 of 9,010 (1.83 times slower runner); Build run 50365398322 (Windows, `012670a4`): 602 failures and 5 timeouts in 8,525. Logs kept outside the tree.
- Local runs on Linux at `6921dafe`, the factory stopped (decision 10): run A (`core.autocrlf=true`) 31 failures (24 factory, vh-w0nd1; 6 line endings; vh-ve2se's confirm test); run B (`TMPDIR` through a symlink) 27 failures (26 path class; vh-ve2se's).
- `devenv shell -- cargo check --all-features --locked` at `010fd64b`: clean, 1 min 2 s (2026-12-19 12:47Z).

## The to-do list

The design's Part F tables and Part B2's outcomes O-1 to O-6 are the list; each row's state is recorded under its task below.

## Tasks

### Task 0

Done 2026-12-19: main merged (`010fd64b`), citations stand (no code change since `6921dafe`), this ledger started, `cargo check` clean.

(Each task: base and head commits, what ran by exact name and its result, causes found, test edits beyond E-1 to E-28 with their kind (decision 16), filtered runs with their filters, clause counts and results.)

## Gate list (K-15)

None yet.

## Rulings in execution

None yet.
