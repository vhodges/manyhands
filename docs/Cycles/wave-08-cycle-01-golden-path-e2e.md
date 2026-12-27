---
id: 01MA29XZYRM8NH4W002DEGN5PH
title: 'Wave 08 Cycle 01: Golden-Path End-To-End Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 01: Golden-Path End-To-End Suite

Ticket: vh-4nrmr (`01MA27VT2WFKFC4HW19T9J51Q1`), branch `manyhands/ticket/01MA27VT2WFKFC4HW19T9J51Q1`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 01 design](../plans/2026-12-17-wave-08-cycle-01-golden-path-e2e-design.md). Plan: [Cycle 01 implementation plan](../plans/2026-12-17-wave-08-cycle-01-golden-path-e2e-implementation.md). No predecessor in this Wave.

Status: **approved**, 2026-12-17 (decision 10): revision 3 (Cycle document `96546818`, design `91cbbff9`, plan `0316a732`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. No named edit to an existing test. Execution: this project's factory (decision 10). Implementation: authorized, 2026-12-17 (decision 11). Nothing has been run yet.

## Purpose And Authority

The Wave replaces AGENTS.md's two-hour fast tier with a CI tier made of the static gates and a small set of end-to-end journeys that drive the `manyhands-cli` binary the way a person or an agent does (Wave decision 1). This Cycle builds those journeys. Cycle 02 puts them into CI and rewrites the rules around them; Cycle 03 makes the old suite, kept whole as the regression suite, faster.

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (decisions 1 to 10, 2026-12-17), this document's Product-Owner Decisions, AGENTS.md on main, and the published skills under `skills/`, which state the CLI behaviour the journeys follow. What a journey does when the CLI answers otherwise than a skill says is decision 8 (design R-10).

## Entry Evidence And Dependency Boundary

- Planned against main `016650d3` (2026-12-16). The ticket's branch was cut from it by `ticket create`.
- No dependency. Cycle 02 (vh-x0fx2) depends on this Cycle, for the target and its command.
- The journeys run against the existing in-process SSH server, `SshRemoteFixture` (`tests/support/ssh_remote.rs:285`), not a container (Wave decision 3).
- This Cycle changes no product code, no existing test and no file under `tests/support/` (K-7). It adds new files under `tests/` and one target to AGENTS.md's fast-tier list (K-9).
- The Wave 08 document and this Cycle's three documents are managed documents on their own branches. A factory worker's clone holds main and the ticket's branch only, so all four are promoted to main before the ticket is queued (Notes For Other Records).

## Scope

1. A new libtest target, `e2e` (`tests/e2e.rs` and `tests/e2e/`), whose journeys run in parallel (or serially under decision 7's fallback), each with its own server, homes, data directories and checkouts.
2. Five journeys (design Part C): the golden path from a clone of an existing remote; a new repository shared the documented way; work closed and promoted with no remote, published later; a collaborator's clone; and the refusals with a changed host key.
3. The measurements of K-8, in a ticket comment.
4. `--test e2e` added to AGENTS.md's fast-tier list (not under decision 7's fallback, design Part E).

## Explicit Exclusions And Downstream Obligations

- CI workflows, the regime text in AGENTS.md and CONTRIBUTING, and the skills: Cycle 02.
- Cargo profile changes: Cycle 02 (Wave decision 10). This Cycle only measures.
- nextest and the SSH harness's runner: Cycle 03.
- Deleting, moving or editing any existing test (Wave decision 4).
- Publishing a first main branch to an empty remote through Manyhands: vh-km5zg, outside the Wave (Wave decision 9). When it lands, the new-repository journey drops its Git push.
- Passphrase entry at a terminal (a PTY): the journeys check only that a non-interactive run refuses with `unlock_required`.
- The desktop: the journeys drive the CLI only.
- Obligations to Cycles 02 and 03 and to the owner: Notes For Other Records At Approval.

## Departures From The Ticket

1. **AGENTS.md is edited.** The ticket puts AGENTS.md out of scope (Cycle 02's). This Cycle adds one target to the fast-tier list, because AGENTS.md says a new integration target is added there; Cycle 02 rewrites the section.
2. **The fast tier, not the SSH tier.** AGENTS.md puts a target that uses `tests/support/ssh_harness.rs` in the SSH tier (`AGENTS.md:67-68`). `e2e` mounts that file only for its signal guard and does not use its runner: it runs in parallel in seconds, so it belongs with the fast targets. Under decision 7's fallback it uses the runner, and goes in the SSH tier instead (design Part E).
3. **vh-fcpb6 is closed by the owner after merge**, not at this Cycle's close as the ticket says: the factory's closer closes only its own ticket (K-10).
4. **The Build workflow's test list is Cycle 02's**: a factory worker may not change CI files (`.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode).

## Required Contract

K-1. **The target.** `tests/e2e.rs` is a libtest target (auto-discovered; no `[[test]]` entry) holding five `#[test]` journeys that libtest runs in parallel; or, under decision 7's fallback, a `harness = false` target with a `[[test]]` entry whose five journeys the SSH harness runs serially (design R-1). Each journey has its own `SshRemoteFixture`, its own temporary homes and data directories, and its own checkouts. The test process never connects over SSH: every SSH connection is made by a `manyhands-cli` child. The test process uses Git only locally, by path, on the server's bare repository and on the checkouts (design R-3). No real sleep.

K-2. **The golden path** (design J1), from a Git clone of a remote whose main has no Manyhands configuration: `key import` and `key select`; `repo enable` with an identity; `remote select`; `host observe` and `host approve`; `poll once` and `repo sync`; `ticket create`, `ticket show` and `ticket save`; `comment add`, published; `document create`, `document show` and `document save`; `ticket list` and `repo inspect`; `ticket close`, published; `document promote`, published. Afterwards the server's main holds the ticket's closure and the document; the ticket's branch, published by the comment, is gone from the server; and the document's local branch and worktree are gone.

K-3. **A new repository** (design J2), in the getting-started skill's order: the server's main deleted so the remote is empty; `repo create` and a ticket with no remote; the key, `remote add`, `remote select`, `host observe` and `host approve`; `poll once`; the person's push of the first main branch, done by the test with Git by path (Wave decision 9); `poll once` again; and `ticket close`, published.

K-4. **Offline, then published** (design J3): a clone enabled with no remote selected; a ticket closed and a document promoted, each with publication `pending` (the close's `data.publication_pending` `no_publication_remote`); then the key, `remote select`, `host approve`, `poll once` and `repo sync`, after which the server's main holds both.

K-5. **A collaborator** (design J4): checkout A, onboarded as in K-2, publishes a ticket and a comment. Checkout B, a second clone of the same server with its own home and data directory, made after that, is enabled, needs and gets `repo identity-set`, and is onboarded; its onboarding poll brings in A's ticket, and `ticket show` and `comment list` read A's ticket and comment. B replies; A's `poll once` brings the reply in. A closes the ticket (published). B's `poll once` reports the ticket closed and keeps its context; B's `poll once --retire-completed` retires it, and B's `ticket show` then reads `closure.state` `closed` with `context.kind` `primary`.

K-6. **Refusals and a changed host key** (design J5), on a checkout onboarded as in K-2: a second `ticket save` of ticket X with a spent observation answers `external_change` (exit 3) and changes nothing; with ticket Q depending on ticket P, `ticket list --ready` holds P and not Q and `ticket list --blocked` holds Q; the server rotates its host key between P's close prepare and confirm, the confirm answers `host_replacement_required` (exit 3) and the server's main does not change, `host replace` pins the new key, and the same close request sent again finishes, with Q in `made_ready`; last, with a new passphrase-protected key imported and selected, `poll once` answers `unlock_required` (exit 3), and `comment add` on X saves the comment without pushing it.

K-7. **Nothing else changes.** No file under `src/`, no existing test, no file under `tests/support/` and no CI file is edited, and `Cargo.toml` only gains decision 7's `[[test]]` entry if the fallback is taken. When the CLI answers otherwise than the design says, decision 8 governs (design R-10): at a stop step the implementer comments, sets `waiting` and stops, changing no product code and loosening no assertion; at a record step it asserts what the CLI answers, if nothing is lost and the journey can go on, and records the difference.

K-8. **Measurements**, recorded in a ticket comment with the commit and the conditions (decision 9): the time from a library change to the result (a `touch` of a library file, then the target built and run); the time of the run alone, twice, with libtest's `finished in`; each journey's time by exact name; and the serial time with one test thread, unless the fallback was taken. The test run's target is under two minutes; if it is over, the comment says so with the numbers.

K-9. **The list.** `--test e2e` is added to AGENTS.md's fast-tier command (or, under the fallback, left to the SSH tier's first row).

K-10. **vh-fcpb6.** The journey of K-5 is the coverage that supersedes vh-fcpb6 (Wave decision 8). After this Cycle merges, the owner closes vh-fcpb6 as superseded.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | The target's five tests run in one `cargo test --test e2e` (`5 passed`, or `5 SSH cases passed` under the fallback); `grep -rn sleep tests/e2e.rs tests/e2e/` finds nothing; a read shows one fixture per journey and no SSH URL opened by the test process. |
| K-2 to K-6 | Each journey passes. The review-ready comment reproduces the design's Coverage table, one row per flow and edge case of Wave decision 2, with the assertion that fails without the behaviour and its result, and lists each record step's actual answer. |
| K-7 | `git diff --stat main...HEAD` lists only `tests/e2e.rs`, files under `tests/e2e/`, `AGENTS.md` (or, under the fallback, `Cargo.toml` instead) and the ticket's own files under `.manyhands/`; `git diff --stat main...HEAD -- src tests/support .github` is empty, and so is `-- Cargo.toml` unless the fallback was taken. |
| K-8 | The measurement comment on the ticket. |
| K-9 | The line in AGENTS.md's diff. |
| K-10 | vh-fcpb6 closed by the owner after merge; not part of this Cycle's review. |
| Platforms | The reviewer checks by reading that the target uses nothing Unix-only without a non-Unix path (design R-14); its first macOS and Windows runs are Cycle 02's. |
| Gates | The three static gates across the whole tree; `git merge-tree --write-tree HEAD main` clean. |

## Product-Owner Decisions

1. **The Wave's decisions govern** (2026-12-17): Wave 08 decisions 1 to 10, in particular the journeys and edge cases of decision 2, the in-process SSH server of decision 3, no test deleted (decision 4), and vh-fcpb6 superseded (decision 8).
2. **The golden path starts from a clone of an existing remote** (2026-12-17, Wave decision 9). A new repository gets its own journey that follows the documented way to share it: the person pushes the first main branch with Git, which the test does. The gap is vh-km5zg. Rejected: fixing the gap first in a prerequisite ticket, and fixing it inside this Cycle.
3. **Build-time tuning moves to Cycle 02** (2026-12-17, Wave decision 10). Rejected: Cargo profile changes in this Cycle.
4. **All four edge cases** (2026-12-17, Wave decision 2): an existing repository and a changed host key; offline then published; a collaborator's clone; the refusals. The existing-repository case is a configured clone's `repo enable` and `repo identity-set` (design J4.3).
5. **The factory implements it** (2026-12-17): once the documents are approved and promoted to main, the ticket is queued for the factory. Execution method to confirm at approval; another method needs a plan revision, because the plan follows the factory mode.
6. **The planning documents are managed documents** (standing owner preference, 2026-11-25): created with `document create` and published with `item sync`, so the owner reviews them in the desktop; promoted after approval.
7. **The serial fallback is pre-approved** (2026-12-17). If the first contact shows the in-process server failing under libtest's parallel threads for a reason the fixture's process model explains, the worker switches the target to the SSH harness's serial runner (`harness = false`, a `[[test]]` entry), records why, and carries on (design R-1). Rejected: stopping for the owner at that checkpoint.
8. **A different answer is handled by its source** (2026-12-17). Where the design follows what a skill states as verified, or what an existing test asserts, the worker stops and sets `waiting`: a likely product defect. Where the skill itself marks the behaviour not verified or expected (the empty remote's polls, `comment add` with a protected key, a peer's ticket that exists only on its branch), the journey asserts what the code does, if nothing is lost, and the gap is recorded for Cycle 02's skill rewrite (design R-10). Rejected: always stopping, and always asserting the code.
9. **A factory worker's timing counts** (2026-12-17) as the measurement on the owner's machine, with its conditions recorded; it is rerun outside the factory only if it is over two minutes. Rejected: a rerun outside the factory in every case.
10. **Approved** (2026-12-17): the three documents at revision 3, with no named edit to an existing test, and this project's factory as the execution method.
11. **Implementation authorized** (2026-12-17): once the Wave 08 document and these three documents are promoted to main, the ticket is queued for the factory.

## Known Limits

- L-1. The journeys run on Linux until Cycle 02's first four-platform run.
- L-2. A new repository's first main branch reaches the server by the test's Git push, not through Manyhands (vh-km5zg).
- L-3. Passphrase entry is not driven; only its refusal is.
- L-4. The journeys check what the CLI answers and what the server holds, not the human output and not output privacy, which the SSH-harness targets keep.
- L-5. The server's Git helpers inherit the test process's environment (design Risks), so a developer's own Git configuration can reach them in a local run.

## Open Questions

None.

## Notes For Other Records At Approval

These go on the records named, by the owner or the planning session at the owner's request, when the documents are approved; a factory worker cannot write them.

- **Before queueing:** promote the Wave 08 document and this Cycle's three documents to main; then set the ticket's `queue` to `implementation` with its status `open`.
- **On vh-x0fx2 (Cycle 02), a comment:** add `--test e2e` to the Build workflow's test list; `cargo test --all-features --test e2e` links the desktop binary too, which counts against the ten-minute budget (consider running it without `--all-features`, since it needs only `manyhands-cli`); `e2e` depends on `tests/support/ssh_*`, so the rewritten path table must list it for changes there; the fixture's Git helpers inherit the environment (L-5); whether decision 7's fallback was taken (from this ticket's comments); the record steps' actual answers (from the review-ready comment), for the skills rewrite; and the measurements.
- **On vh-necew (Cycle 03), a comment:** `e2e` uses `ssh_harness::signals::run_case` from a libtest target; a change to the harness for nextest keeps that usable; under the fallback `e2e` is one more SSH-harness target for nextest's protocol.
- **At review:** if the measurement comment shows the test run at two minutes or more, rerun Part D's measurement outside the factory (decision 9).
- **After the close:** tick Cycle 01's boxes in the Wave 08 document, and close vh-fcpb6 as superseded (K-10).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-17 | What the CI tier holds, what happens to the old suite, when CI runs, what an implementer runs at review-ready | decision | Wave decisions 1, 4, 5, 6, 7 | the owner's answers in chat |
| Planning | Which edge cases the journeys cover | decision | All four (decision 4 here, Wave decision 2) | the owner's answers in chat |
| Planning | A container remote (testcontainers) or the in-process server | decision | The in-process server (Wave decision 3): the server's start is cheap; the SSH tier's cost is its case count, its serial runner and a child process per case; Docker is not available on the macOS and Windows runners | `tests/support/ssh_remote.rs:285-389`, `tests/support/ssh_harness.rs:100-128`; 0.8 s per case in `remote_observation` (`docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md:197`) |
| Planning | The fixture's server starts with a main branch of its own, so a `repo create` repository has unrelated history; the skills say a first main branch on an empty remote is the person's push, and a sync against an empty remote once left a stuck operation | decision | Golden path from a clone; new repository shared the documented way; vh-km5zg filed (decision 2) | `tests/support/ssh_remote.rs:298-314`; `skills/manyhands-getting-started/SKILL.md` step 6; `skills/manyhands-recovery/SKILL.md` "Verified once" |
| Planning | Cargo profile tuning in this Cycle or the next | decision | Cycle 02 (decision 3) | the owner's answer in chat |
| Planning | The SSH targets need a custom runner; can a libtest target hold the fixture? | settled | Yes, if the test process makes no SSH connection of its own and each journey runs inside the harness's signal guard (design R-1 to R-3) | `tests/support/ssh_harness.rs:13-46`; `src/runtime.rs:25-35`; `tests/support/ssh_signals.rs:34-45`; `tests/support/git_home.rs:93` |
| Planning | A factory worker may not change CI files, and the Build workflow's test list is one | settled | The Build list moves to Cycle 02 (departure 4) | `.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode; `src/factory/paths.rs:253-286` |
| Review round 1, source and feasibility, at revision 1 | 0 Blocking, 5 Important, 7 Minor, 3 suspected | settled | All applied in revision 2: `--request-id` on every write (design F-8, Part B `mutate`); B's materialization asserted on its onboarding poll; the host-key change moved onto P's close, whose same request then finishes (J5.3); journey 2's poll order; `#![allow(dead_code)]` in the driver; `crate::support` paths, `cargo fmt`, `Checkout`; no server check of a never-published branch; raw-output checks before `json()`; `main...HEAD`; the fallback's commands and tier; measurement by `touch`; the suspected points as U-6 and U-7 | the reviewer's report; `src/bin/manyhands-cli/parse.rs:334-349`; `tests/cli_remote/lifecycle.rs:1340-1365`; `tests/cli_remote/collaboration.rs:794-801` |
| Review round 1, contract and consistency, at revision 1 | 3 Blocking, 11 Important, 7 Minor | settled, except three owner questions | Blocking: a Coverage table maps every flow and edge case to a failing assertion (design Coverage); one rule for a different answer (decision 8, design R-10); the fallback made an owner decision (decision 7) with K-1, K-7 and Part E amended. Important: `repo identity-set` for a configured clone; explicit expected poll answers (R-12); the getting-started order in journey 2; the factory "Never" list scoped and the long-command rule cited in the plan; departures recorded; the promotion precondition; Notes For Other Records; the measurement steps; a platform evidence row. Minor: field paths, a new protected key, request IDs, cross-references, `Checkout`, a comment after each task, decision 5's method note | the reviewer's report; `skills/manyhands-repositories/SKILL.md` "Onboarding a clone"; `skills/manyhands-getting-started/SKILL.md` steps 4 to 6 |
| Review round 1, owner questions | The fallback, a different answer, and the factory's timing | decision | Decisions 7, 8 and 9 | the owner's answers in chat |
| Review round 2, scoped re-review, at revision 2 | 0 Blocking, 1 Important, 6 Minor, 2 nits | settled | All applied in revision 3: a first parallel run at Task 3, the fallback allowed at any run before review-ready, and the whole-target run before the AGENTS.md commit (design R-1, U-1; plan Tasks 3 and 6); `repo sync`'s `effects.publication`; the measurement script's `set -e`, the named serial line, wall time under the fallback and the `touch` caveat; the fallback's 100-second watchdog; the record-step definition matched to decision 8; decision 9's rerun assigned; the fallback named where the text assumed parallel runs; two citations | the reviewer's report; `tests/cli_remote/collaboration.rs:768-771`; `tests/support/ssh_harness.rs:237` |
| Approval, 2026-12-17 | The documents, the execution method and implementation | decision | Decisions 10 and 11 | the owner's answer in chat |
