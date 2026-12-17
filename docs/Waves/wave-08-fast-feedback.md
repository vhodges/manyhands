---
id: 01MA27VRFP86953GFRGEPT7ENT
title: 'Wave 08: Fast feedback'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08: Fast feedback

## Theme

The test suite has outgrown the loop it is meant to serve. The full suite took 4 h 21 min on the owner's machine (2026-12-14). The fast tier that AGENTS.md asks for at every review-ready takes over two hours, and the SSH tier adds more than one and a half. On GitHub the last Build run took 3.5 to 5.3 hours per platform (2026-11-23), the last green run was 2026-10-20, and nothing has run since. Agents working a ticket spend most of their wall clock waiting for tests, and a factory worker cannot hold a run that long.

This Wave sets up a fast feedback loop. A new CI tier of end-to-end journeys drives the CLI binary through the flows people use, and runs with the static gates on every push in under ten minutes, the journeys themselves ideally in under two. Every existing test stays, as a regression suite that runs nightly and before a release, and is made faster. AGENTS.md, CONTRIBUTING and the skills move to the new regime.

Planned with the owner in chat on 2026-12-17, from four tickets in this area: vh-necew (speed up the test suite), vh-x0fx2 (shorten the native CI loop), vh-fdp7z (hygiene and test-support leftovers) and vh-fcpb6 (a real context retirement in tests without SSH). There is no PRD or RFC: the owner's decisions below are the design authority, and each Cycle's own documents carry the detail.

Each ticket is one Cycle with its own branch and worktree, and carries `wave: "08"` and its `cycle` number as front-matter fields. Tick a ticket's last box when `ticket close` has merged it.

## Owner decisions

Made in chat on 2026-12-17: decisions 1 to 8 while the Wave was planned, 9 and 10 while Cycle 01 was planned.

1. **The CI tier** is the static gates (`cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, `cargo check --all-features`) and a new end-to-end target. Unit and integration tests run for the code a change touches at review-ready, and all together in the regression suite. It replaces AGENTS.md's fast tier, its SSH-tier path table and its 2026-11-02 stopgap.
2. **The end-to-end journeys** drive the `manyhands-cli` binary with `--json` and cover: initialize a repository, add a key, approve the remote's host key, create a ticket, update a ticket, add a comment, create a document, update a document, close a ticket, promote a document, `repo inspect` and `ticket list`. Their edge cases: enabling an existing repository and a changed host key refused; a close and a promote made with no remote, published once the remote is approved; a collaborator's clone that sees the other's ticket and comments and retires a ticket the other closed; and refusals (a stale save, a protected key in a non-interactive run, `ticket list --ready` and `--blocked` with a dependency).
3. **The remote** for the journeys is the existing in-process SSH server (`SshRemoteFixture`, on `russh`), not a container (testcontainers was considered). The server is not what makes the SSH tests slow: their number, their strictly serial runner and a child process per case are. It runs on all four CI platforms, where Docker does not.
4. **Every existing test is kept** as the regression suite, and none is deleted in this Wave. The suite is made faster (Cycle 03).
5. **GitHub CI** runs the CI tier on every push and pull request on Linux x86_64. All four platforms run it on dispatch and before a release.
6. **Regression runs nightly** on main on Linux x86_64, as a scheduled GitHub run, and on all four platforms before a release. A red night becomes a follow-on ticket, not a blocker of other work.
7. **At review-ready** an implementer runs the static gates, the end-to-end target, and the tests of the code the change touches. Between steps the rule stays: only the tests a step wrote or changed, by exact name.
8. **Tickets.** vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`, given its short code on 2026-12-17) becomes Cycle 02 and vh-necew becomes Cycle 03, narrowed (moving SSH cases down a layer and removing real sleeps are dropped). vh-fcpb6 is closed as superseded by Cycle 01's collaborator journey, and its desktop-only rows are dropped. vh-fdp7z stays open outside the Wave; Cycle 02 replaces the stale AGENTS.md timing line it lists.
9. **Initializing and sharing** (made while Cycle 01 was planned). The golden path starts from a clone of an existing remote (`repo enable`). A new repository (`repo create`) gets its own journey that follows the documented way to share it: the person pushes the first main branch with Git, which the test does, and Manyhands publishes the rest. Manyhands cannot yet publish a first main branch to an empty remote; that gap is filed as vh-km5zg, outside the Wave.
10. **Build-time tuning** (made while Cycle 01 was planned): Cargo profile changes belong to Cycle 02, against CI's measured timings. Cycle 01 only measures.

## Baseline

Measured before the Wave, from the execution ledgers and `gh run view`:

| What | Size | Time |
| --- | --- | --- |
| Full suite, owner's machine (2026-12-14) | about 7,500 libtest tests and 1,535 SSH cases | 4 h 21 min |
| `--lib` | about 2,500 tests | 68 to 95 min |
| `--bin manyhands` (desktop) | about 2,100 tests | about 35 min |
| The 11 SSH-harness targets | 1,535 cases, one at a time | about 1 h 41 min (`mutation_remote`, 811 cases, 52 min) |
| GitHub Build, Linux x86_64 (2026-11-23) | the same list, debug build after a release build | 226 min (build 11, tests 212) |
| GitHub Build, Windows x86_64 (2026-11-23) | | 320 min (debug compile alone about 15) |

## Implementation Cycles

Filed and rewritten on 2026-12-17. Cycle 02 depends on Cycle 01, and Cycle 03 on Cycle 02.

### Cycle 01, vh-4nrmr: Golden-path end-to-end suite

- [x] An `e2e` target whose journeys drive the CLI binary against the in-process SSH server, in parallel, with no sleeps
- [x] The golden path through the twelve flows, from a clone of an existing remote, the remote checked with Git
- [x] A new repository, shared the documented way (decision 9)
- [x] The edge cases of decision 2
- [x] Build and run time measured; the run under two minutes on the owner's machine, or the gap reported (about 9 s; 22 s from a library change to the result)
- [x] vh-fcpb6 closed as superseded
- [x] Reviewed and closed (merged 2026-12-17 at `397e8372`)

### Cycle 02, vh-x0fx2: CI and the new test regime

- [ ] A CI workflow on push and pull request (Linux x86_64): the static gates and `e2e`, under ten minutes
- [ ] A nightly regression workflow on main (Linux x86_64); the Build workflow on dispatch and before a release (four platforms)
- [ ] One pinned Rust toolchain for CI and release; job timeouts; Cargo profile changes if CI's timings call for them (decision 10)
- [ ] AGENTS.md, CONTRIBUTING, the published and installed skills and the factory role checks on the new regime
- [ ] Reviewed and closed

### Cycle 03, vh-necew: A faster regression suite

- [ ] `cargo-nextest` in Devenv and in the regression workflows, with this project's profiles
- [ ] The SSH harness speaks nextest's list and exact protocol, so its cases run in parallel
- [ ] A documented slowest-tests report; before and after numbers recorded
- [ ] Reviewed and closed

## Related tickets

- **vh-fdp7z** (hygiene and test-support leftovers): stays open outside the Wave. Cycle 02 replaces its stale AGENTS.md timing line.
- **vh-fcpb6** (`01M73V523V9Y51FVSC7CRZH839`, a real context retirement in tests without SSH): superseded by Cycle 01's collaborator journey (decision 8).
- **vh-h461k** (factory mode's long-command rule): the regime of decision 7 shortens what a factory worker runs at review-ready, but a regression run can still outlast a harness's foreground limit, so its skill text still applies.
- **vh-km5zg** (publish a new repository's first main branch to an empty remote): found while Cycle 01 was planned, filed outside the Wave (decision 9). When it lands, Cycle 01's new-repository journey drops its Git push.
