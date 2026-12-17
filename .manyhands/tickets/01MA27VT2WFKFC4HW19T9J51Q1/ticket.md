---
slug: vh-4nrmr
cycle: '01'
wave: '08'
queue: implementation
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-17T22:23:40Z
id: 01MA27VT2WFKFC4HW19T9J51Q1
title: 'Wave 08 Cycle 01: Golden-path end-to-end suite'
type: cycle
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Wave 08 Cycle 01 (docs/Waves/wave-08-fast-feedback.md). The Wave has no PRD or RFC: the owner's decisions of 2026-12-17, recorded in the Wave document (decisions 1 to 8), are the design authority (decisions 9 and 10 added the same day). No dependencies.

Scope:

- A new integration target, `e2e`, whose journeys drive the `manyhands-cli` binary with `--json --non-interactive` against the existing in-process SSH server (`SshRemoteFixture` in `tests/support/ssh_remote.rs`). Each journey has its own server, isolated home and data directory; journeys run in parallel; no real sleeps.
- The golden path through the twelve flows of decision 2, starting from a clone of an existing remote (`repo enable`): add a key, approve the remote's host key, create and update a ticket, add a comment, create and update a document, close a ticket, promote a document, `repo inspect` and `ticket list`. What the remote received is checked with Git.
- A new-repository journey: `repo create`, work with no remote, then the documented way to share it, in which the person pushes the first main branch with Git (the test does that push), and Manyhands publishes the rest (decision 9; vh-km5zg tracks the gap).
- The edge cases of decision 2: enabling an existing repository and a changed host key refused; a close and a promote made with no remote, published once the remote is approved; a collaborator's clone that sees the other's ticket and comments and retires a ticket the other closed; and refusals (a stale save, a protected key in a non-interactive run, `ticket list --ready` and `--blocked` with a dependency).
- Measurement: the target's run time on the owner's machine, and the time from a one-line library change to its result, recorded in a ticket comment. Cargo profile changes are Cycle 02's (decision 10).
- vh-fcpb6 (`01M73V523V9Y51FVSC7CRZH839`) closed as superseded at this Cycle's close (decision 8).

Out of scope: the CI workflows, AGENTS.md, CONTRIBUTING and the skills (Cycle 02); nextest and the SSH harness's runner (Cycle 03); deleting or moving any existing test (decision 4).

Acceptance:

- `cargo test --all-features --locked --test e2e` passes through Devenv, and its test run takes under two minutes on the owner's machine; if not, the gap is reported with the measured numbers.
- Every flow and edge case of decision 2 maps to a journey step that fails without the behaviour it checks.
- The target is written to run on all four CI platforms, with a platform gate only where an existing test already has one (such as `key generate` on Windows); its first four-platform run is Cycle 02's.
- The static gates pass. Reviewed and closed.

Planned and approved on 2026-12-17 (Cycle decisions 10 and 11): implement it by the approved plan, docs/plans/2026-12-17-wave-08-cycle-01-golden-path-e2e-implementation.md, under the design docs/plans/2026-12-17-wave-08-cycle-01-golden-path-e2e-design.md and the Cycle document docs/Cycles/wave-08-cycle-01-golden-path-e2e.md, all on main. Where this body and those documents differ, the documents govern (they record the departures).