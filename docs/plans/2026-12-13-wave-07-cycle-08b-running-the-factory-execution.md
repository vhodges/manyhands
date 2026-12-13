# Wave 07 Cycle 08b Execution Ledger

Ticket: vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`), branch `manyhands/ticket/01M9N86QJSJ10BE2TRAESHVF84`. Cycle document `01M9QK1TV23VAFTNN203FP6AAA`, design `01M9QK1W57D2MTS6FPKBV1XZ0F`, plan `01M9QK1XFEC4SWWNX1CSN7RQCS` (approved at revision 3, decision 18; revision 4 at `918744c7`, `0450a3a3`, `11f63291`). This ledger is not a managed document. Evidence files: [the evidence folder](2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/).

Execution: inline, operated by the planning session with the owner (decision 20). Implementation authorized 2026-12-13 (decision 21). Named edit E-1 approved (decision 19).

## Baseline

- 2026-12-13, Task 0. `origin/main` `e70c5f73`, already merged into the branch as `d858f494` (planning, merged not rebased); Task 0's merge was a no-op. Branch HEAD before Task 0's commit: `22fdc4d8` (the planning comment).
- The design's citations B-1 to B-20 were checked by the round 1 and round 2 reviews at `d858f494`; no code has changed on main or the branch since (the branch's later commits are comments).
- The four first tickets, read from the main checkout: vh-yh1jn (`01M98Y33A9XWTGT5AVCRQC1VZ1`, `e9ba04ec`), vh-bctbr (`01M98Y320YWRV7NWKMAR3STDR8`, `a7c4f6a4`), vh-gpypt (`01M8QCNPZKYDYKN2QZCFR3GBGB`, `75ac15e1`, type `defect`) and vh-dbkt0 (`01M8PS0TPK4CSRECKJF9DSMD9J`, `504ee7fb`, its dependency closed): each open, unblocked, in no queue, with no priority or assignee; each local worktree clean and its branch equal to the published one.
- The hub follow-up filed: vh-wfzzd (`01M9QRP7TAYA36FSBQ60CECYSS`), depending on this ticket, with the Cycle document's obligations 1 to 5 on it; published.
- The agent's CLI: `target/debug/manyhands-cli` in the main checkout, built from main at or after `9bddbe1a` (main has changed no `src/` since).

## Corrections

None yet.

## Rulings

None yet beyond the design's R-1 to R-26.

## Setup

Tasks 1 to 3.

## Runs

One line per factory run: run, ticket, agent and worker, start and end (UTC), end and outcome, guard answer, published commits, evidence file.

## Journeys

| Journey | Tickets and runs | Evidence | Result |
| --- | --- | --- | --- |
| 1 | | | |
| 2 | | | |
| 3 | | | |
| 4 | | | |
| 5 | | | |
| 6 | deferred (decision 3) | vh-wfzzd | deferred |
| 7 | | | |

## Measurements

The design's Part G, one row per item, filled as the runs show it.

## Findings

Defects and gaps the runs and this Cycle's planning show, each with its ticket ID once filed.

- Planning: the flake's source filter leaves out the JSON the CLI compiles in (fixed in Task 1's ticket).
- Planning: `skills/manyhands-factory/SKILL.md:286` (the operator resolves a park in the factory clone) and `:299` (never run Git in the factory's clones) disagree (design R-24); to file in Task 15.

## After-merge suite

Task 17.

## Review and closure

Task 18.
