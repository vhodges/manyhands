---
id: 01MA29XZYRM8NH4W002DEGN5PH
title: 'Wave 08 Cycle 01: Golden-Path End-To-End Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 01: Golden-Path End-To-End Suite

Ticket: vh-4nrmr (`01MA27VT2WFKFC4HW19T9J51Q1`), branch `manyhands/ticket/01MA27VT2WFKFC4HW19T9J51Q1`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 01 design](../plans/2026-12-17-wave-08-cycle-01-golden-path-e2e-design.md). Plan: [Cycle 01 implementation plan](../plans/2026-12-17-wave-08-cycle-01-golden-path-e2e-implementation.md). No predecessor in this Wave.

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Purpose And Authority

The Wave replaces AGENTS.md's two-hour fast tier with a CI tier made of the static gates and a small set of end-to-end journeys that drive the `manyhands-cli` binary the way a person or an agent does (Wave decision 1). This Cycle builds those journeys. Cycle 02 puts them into CI and rewrites the rules around them; Cycle 03 makes the old suite, kept whole as the regression suite, faster.

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (decisions 1 to 10, 2026-12-17), this document's Product-Owner Decisions, AGENTS.md on origin/main, and the published skills under `skills/`, which state the CLI behaviour the journeys follow. Where a skill and the code disagree, the code's answer is what the journey asserts, and the gap is reported (K-7).

## Entry Evidence And Dependency Boundary

- Planned against origin/main `016650d3` (2026-12-16). The ticket's branch was cut from it by `ticket create`.
- No dependency. Cycle 02 (vh-x0fx2) depends on this Cycle, for the target name and its command.
- The journeys run against the existing in-process SSH server, `SshRemoteFixture` (`tests/support/ssh_remote.rs:285`), not a container (Wave decision 3).
- This Cycle changes no product code, no existing test and no file under `tests/support/` (K-7). It adds new files under `tests/` and one target to AGENTS.md's fast-tier list (K-9).

## Scope

1. A new libtest target, `e2e` (`tests/e2e.rs` and `tests/e2e/`), whose journeys run in parallel, each with its own server, homes, data directories and clones.
2. Five journeys (design Part C): the golden path from a clone of an existing remote; a new repository shared the documented way; work closed and promoted with no remote, published later; a collaborator's clone; and the refusals with a changed host key.
3. The measurements of K-8, in a ticket comment.
4. `--test e2e` added to AGENTS.md's fast-tier list.

## Explicit Exclusions And Downstream Obligations

- CI workflows, the regime text in AGENTS.md and CONTRIBUTING, and the skills: Cycle 02.
- Cargo profile changes: Cycle 02 (Wave decision 10). This Cycle only measures.
- nextest and the SSH harness's runner: Cycle 03.
- Deleting, moving or editing any existing test (Wave decision 4).
- Publishing a first main branch to an empty remote through Manyhands: vh-km5zg, outside the Wave (Wave decision 9). When it lands, the new-repository journey drops its Git push.
- Passphrase entry at a terminal (a PTY): the journeys check only that a non-interactive run refuses with `unlock_required`.
- The desktop: the journeys drive the CLI only.
- Obligation to Cycle 02: the CI command is `cargo test --all-features --locked --test e2e`; the measured times are in this ticket's comments; the target has not yet run on macOS or Windows; and `--test e2e` is not yet in the Build workflow's test list, because a factory worker may not change CI files (the working-on-a-ticket skill's factory mode), so Cycle 02 adds it.
- Obligation to the owner after this Cycle merges: close vh-fcpb6 (`01M73V523V9Y51FVSC7CRZH839`) as superseded (K-10). The factory's closer closes only this ticket.

## Required Contract

K-1. **The target.** `tests/e2e.rs` is a libtest target (auto-discovered; no `[[test]]` entry) holding five `#[test]` journeys that libtest runs in parallel. Each journey has its own `SshRemoteFixture`, its own temporary homes and data directories, and its own clones. The test process never connects over SSH: every SSH connection is made by a `manyhands-cli` child. The test process uses Git only locally, by path, on the server's bare repository and on the clones (design R-3). No real sleep.

K-2. **The golden path** (design Part C, journey 1), from a Git clone of a remote that has a main branch and no Manyhands configuration: `key import` and `key select`; `repo enable` with an identity; `remote select`; `host observe` and `host approve`; `poll once` and `repo sync`; `ticket create`, `ticket show` and `ticket save`; `comment add`, published; `document create`, `document show` and `document save`; `ticket list` and `repo inspect`; `ticket close`, published; `document promote`, published. After the close and the promote the server's main branch holds the ticket's closure and the document, and the ticket's and document's branches are gone from the server.

K-3. **A new repository** (journey 2): `repo create` in an empty directory, a ticket created with no remote, `remote add`; the server's own main branch deleted so the remote is empty; the person's push of the first main branch, done by the test with Git by path (Wave decision 9); then `key import`, `key select`, `remote select`, `host approve`, `poll once`, `repo sync`, and `ticket close` published.

K-4. **Offline, then published** (journey 3): a clone enabled with no remote selected; a ticket closed and a document promoted, each with publication `pending` (`pending_no_remote`); then the key, `remote select`, `host approve`, `poll once` and `repo sync`, after which the server's main branch holds both.

K-5. **A collaborator** (journey 4): clone A set up as in K-2 publishes a ticket and a comment. Clone B, a second clone with its own home and data directory, is enabled and set up; its `poll once` brings in A's ticket, and `ticket show` and `comment list` read A's ticket and comment. B replies; A's `poll once` brings the reply in. A closes the ticket (published). B's `poll once` reports the ticket closed and keeps its context; B's `poll once --retire-completed` retires it, and B's `ticket show` then reads `closure.state` `closed` with `context.kind` `primary`.

K-6. **Refusals and a changed host key** (journey 5), on a clone set up as in K-2: a second `ticket save` with a spent observation answers `external_change` (exit 3) and writes nothing; with ticket B depending on ticket A, `ticket list --ready` holds A and not B and `ticket list --blocked` holds B, A's close answers B in `made_ready`, and `ticket list --ready` then holds B; after the server rotates its host key, `repo sync` answers `host_replacement_required` (exit 3) and the server receives nothing, `host replace` (prepare and confirm) pins the new key, and the same `repo sync` request then completes; last, with a passphrase-protected copy of the key imported and selected, `poll once` answers `unlock_required` (exit 3) and `comment add` answers `partial` with `unlock_required` (exit 4), its comment saved and the server's branch unchanged.

K-7. **Nothing else changes.** No file under `src/`, no existing test and no file under `tests/support/` is edited. If a journey shows the product doing something other than the skills and K-2 to K-6 say, the implementer stops, records the request, the answer and the step, and asks the owner (factory status `waiting`); it does not change product code or weaken the assertion.

K-8. **Measurements**, on the owner's machine, recorded in a ticket comment: the time of `cargo test --all-features --locked --test e2e --no-run` after a one-line change to a library file; the time of the test run itself (the build done); each journey's time if libtest's output allows; and the conditions (factory worker or not, other load). The test run's target is under two minutes; if it is over, the comment says so with the numbers.

K-9. **The list.** `--test e2e` is added to AGENTS.md's fast-tier command. The Build workflow's list is Cycle 02's (a factory worker may not change CI files).

K-10. **vh-fcpb6.** The journey of K-5 is the coverage that supersedes vh-fcpb6 (Wave decision 8). After this Cycle merges, the owner closes vh-fcpb6 as superseded.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | The target compiles on Linux under the static gates; its five tests run in one `cargo test --test e2e` with `5 passed`; a read of `tests/e2e.rs` and `tests/e2e/` shows no `sleep`, no SSH URL opened by the test process, and one fixture per journey. |
| K-2 to K-6 | Each journey passes; each step's assertion is named in the review-ready comment, mapped to its K row. |
| K-7 | `git diff --stat main...HEAD` lists only `tests/e2e.rs`, files under `tests/e2e/`, `AGENTS.md` and the ticket's own files under `.manyhands/` (its status and comments). |
| K-8 | The measurement comment on the ticket. |
| K-9 | The line in AGENTS.md's diff. |
| K-10 | vh-fcpb6 closed by the owner after merge; not part of this Cycle's review. |
| Gates | The three static gates across the whole tree; `git merge-tree --write-tree HEAD main` clean. |

## Product-Owner Decisions

1. **The Wave's decisions govern** (2026-12-17): Wave 08 decisions 1 to 10, in particular the journeys and edge cases of decision 2, the in-process SSH server of decision 3, no test deleted (decision 4), and vh-fcpb6 superseded (decision 8).
2. **The golden path starts from a clone of an existing remote** (2026-12-17, Wave decision 9). A new repository gets its own journey that follows the documented way to share it: the person pushes the first main branch with Git, which the test does. The gap is vh-km5zg. Rejected: fixing the gap first in a prerequisite ticket, and fixing it inside this Cycle.
3. **Build-time tuning moves to Cycle 02** (2026-12-17, Wave decision 10). Rejected: Cargo profile changes in this Cycle.
4. **All four edge cases** (2026-12-17, Wave decision 2): an existing repository and a changed host key; offline then published; a collaborator's clone; the refusals. The golden path itself enables an existing clone, so the "existing repository" case is the golden path's start.
5. **The factory implements it** (2026-12-17): once the documents are approved and promoted to main, the ticket is queued for the factory. Execution method to confirm at approval.
6. **The planning documents are managed documents** (standing owner preference, 2026-11-25): created with `document create` and published with `item sync`, so the owner reviews them in the desktop; promoted after approval.

## Known Limits

- L-1. The journeys run on Linux until Cycle 02's first four-platform run.
- L-2. A new repository's first main branch reaches the server by the test's Git push, not through Manyhands (vh-km5zg).
- L-3. Passphrase entry is not driven; only its refusal is.
- L-4. The journeys check what the CLI answers and what the server holds, not the human output and not output privacy, which the SSH-harness targets keep.

## Open Questions

None.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-17 | What the CI tier holds, what happens to the old suite, when CI runs, what an implementer runs at review-ready | decision | Wave decisions 1, 4, 5, 6, 7 | the owner's answers in chat |
| Planning | Which edge cases the journeys cover | decision | All four (decision 4 here, Wave decision 2) | the owner's answers in chat |
| Planning | A container remote (testcontainers) or the in-process server | decision | The in-process server (Wave decision 3): the server's start is cheap; the SSH tier's cost is its case count, its serial runner and a child process per case; Docker is not available on the macOS and Windows runners | `tests/support/ssh_remote.rs:285-389`, `tests/support/ssh_harness.rs:100-128`; average 0.8 s per case in `remote_observation` (`docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md:197`) |
| Planning | The fixture's server starts with a main branch of its own, so a `repo create` repository has unrelated history; the skills say a first main branch on an empty remote is the person's push, and a sync against an empty remote once left a stuck operation | decision | Golden path from a clone; new repository shared the documented way; vh-km5zg filed (decision 2) | `tests/support/ssh_remote.rs:299-314`; `skills/manyhands-getting-started/SKILL.md` step 6; `skills/manyhands-recovery/SKILL.md` "Verified once" |
| Planning | Cargo profile tuning in this Cycle or the next | decision | Cycle 02 (decision 3) | the owner's answer in chat |
| Planning | The SSH targets need a custom runner; can a libtest target hold the fixture? | settled | Yes, if the test process makes no SSH connection of its own and each journey runs inside the harness's signal guard (design R-1 to R-3); a pre-approved fallback to the SSH harness if the first contact fails (R-1) | `tests/support/ssh_harness.rs:13-46`; `src/runtime.rs:25-35`; `tests/support/ssh_signals.rs:34-45`; `tests/support/git_home.rs:93` |
| Planning | A factory worker may not change CI files, and the Build workflow's test list is one | settled | The Build list moves to Cycle 02, which edits the CI files anyway (K-9, obligation to Cycle 02) | `.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode, "change `.gitattributes`, `.gitmodules` or the CI files" |
