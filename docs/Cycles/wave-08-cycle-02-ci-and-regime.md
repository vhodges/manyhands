---
id: 01MA2P44YM7ME3PMQ8KDGCG81F
title: 'Wave 08 Cycle 02: CI And The New Test Regime'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 02: CI And The New Test Regime

Ticket: vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`), branch `manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 02 design](../plans/2026-12-17-wave-08-cycle-02-ci-and-regime-design.md). Plan: [Cycle 02 implementation plan](../plans/2026-12-17-wave-08-cycle-02-ci-and-regime-implementation.md). Predecessor: Cycle 01, vh-4nrmr (`01MA27VT2WFKFC4HW19T9J51Q1`), approved 2026-12-17 and queued for the factory; not yet merged.

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Purpose And Authority

Cycle 01 builds the end-to-end journeys. This Cycle makes them, with the static gates, the CI tier that runs on every push (Wave decisions 1 and 5); adds the nightly regression run of the whole suite (Wave decision 6); reworks the Build workflow for dispatched four-platform runs; pins one Rust toolchain; and rewrites AGENTS.md, CONTRIBUTING, the README and the project's skills to the new regime (Wave decision 7).

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (decisions 1 to 10), this document's Product-Owner Decisions, AGENTS.md on main, and [Cycle 01's documents](wave-08-cycle-01-golden-path-e2e.md), whose Notes For Other Records hand this Cycle its obligations (also in a comment on this ticket, 2026-12-17).

## Entry Evidence And Dependency Boundary

- Planned against main `2f36d5cc` (2026-12-17), which holds the Wave 08 document and Cycle 01's approved documents. The ticket's branch has main merged in (2026-12-17, by `comment add`).
- **Depends on Cycle 01's merge.** The CI tier runs `--test e2e`, which exists only once Cycle 01 merges. Planning goes ahead now; implementation starts after Cycle 01 closes (Task 0).
- Cycle 03 (vh-necew) depends on this Cycle: it switches the regression run to nextest.
- Research on 2026-12-17 (read-only): the Build workflow runs only on dispatch, its last green run was 2026-10-20, and its 2026-11-23 run took 226 to 320 minutes per platform; its Rust is floating `stable`, which caused every recent lint failure; Release pins Rust 1.98.1 in `packaging/tool-versions.env`; Devenv's Rust is nixpkgs' 1.98.1 today, by its lock, with nothing tying it to the release pin.

## Scope

1. A CI workflow on push and pull request, Linux x86_64: the static gates, the CLI's no-GPUI check, the toolchain check and the `e2e` target (K-1).
2. A nightly regression workflow on main, Linux x86_64: every test target, and the desktop release lint (K-2).
3. The Build workflow reworked: dispatched, with a choice of suite (the CI tier, or the regression suite) and of platforms; no release build in front of the tests (K-3).
4. One pinned Rust toolchain, `packaging/tool-versions.env`, read by every workflow and checked locally (K-4).
5. Build-time tuning, if CI's measured time calls for it (K-5, Wave decision 10).
6. The new regime written down: AGENTS.md, `.github/CONTRIBUTING.md`, `README.md` and the project-only skills (K-6, K-7).
7. Cycle 01's obligations (K-8) and vh-fdp7z's AGENTS.md line (K-9).

## Explicit Exclusions And Downstream Obligations

- The `e2e` target and its journeys: Cycle 01. This Cycle only runs them.
- nextest, the SSH harness's parallel runner, retries for flaky tests: Cycle 03. This Cycle's regression command is plain `cargo test`; Cycle 03 changes it.
- Fixing failures the first nightly or four-platform runs find in the old suite: follow-on tickets (Wave decision 6); they do not hold this Cycle.
- Release automation: the release workflow is unchanged except that it already reads the pinned toolchain this Cycle shares.
- The published skills under `skills/`: none states the old regime (the factory skill's `MANYHANDS_REQUIRE_SANDBOX=0` line stays true), so they are not edited unless Cycle 01's record steps showed a skill wrong (K-8).
- Obligation to Cycle 03: replace the regression command with nextest in the regression workflow, the Build workflow's regression suite and AGENTS.md.

## Required Contract

K-1. **The CI workflow**, `.github/workflows/ci.yml`: runs on every push and pull request, except one that changes only Markdown, `docs/` or `.manyhands/`; on Linux x86_64 (`ubuntu-24.04`); with read-only permissions and no secrets (the factory's CI rule for ticket branches); cancels an older run of the same ref. It runs, in order: the toolchain check (K-4), `cargo fmt --check`, the CLI's no-GPUI check, `cargo clippy --all-targets --all-features --locked -- -D warnings`, and `cargo test --locked --test e2e`. Its target is under ten minutes per run on a warm cache (Wave decision 1).

K-2. **The regression workflow**, `.github/workflows/regression.yml`: runs nightly on main and on dispatch; Linux x86_64; read-only; runs `cargo test --all-features --locked --no-fail-fast` (every target, SSH ones and `e2e` included) with the real-sandbox tests required, then the desktop release lint (`cargo clippy --locked --features desktop --bin manyhands -- -D warnings`, decision 5). A red run is reported to the owner by GitHub and becomes a follow-on ticket (Wave decision 6).

K-3. **The Build workflow**, `.github/workflows/build.yml`: dispatched only, with two inputs: `suite` (`ci`, the default, or `regression`) and `platforms` (`all`, the default, or one of the four). The CI suite runs K-1's steps for the chosen platforms (formatting once, on Linux x86_64) plus the desktop release lint; the regression suite runs K-2's steps. No release build. Pinned toolchain, per-job timeouts. It replaces AGENTS.md's matrix-narrowing commits (the ticket's open point). Before a release the owner dispatches it with `suite: regression`, and its result is information, not a gate (decision 4).

K-4. **One toolchain.** Every workflow installs the Rust that `packaging/tool-versions.env` names, read with `scripts/release/workflow.py tools` as Release does (decision 3). A new `scripts/check-toolchain.sh` fails when `rustc` on the path is not that version; it runs in every workflow and is a fourth static gate in AGENTS.md, so a `devenv update` that moves Devenv's Rust is caught locally.

K-5. **Build time** (Wave decision 10). The first green CI run's timings are recorded. If the run is over ten minutes, the first change is CI-only Cargo settings in the workflow (for example `CARGO_PROFILE_DEV_DEBUG`), measured again; a change to `Cargo.toml`'s profiles, which every developer gets, needs the owner's approval.

K-6. **The regime, written.** AGENTS.md's Development, Testing Strategy, Native CI and Factory workers sections say: between steps, only the tests a step wrote or changed, by exact name; at review-ready, the static gates, `e2e`, and the tests of the area the change touches, from K-7's table (Wave decision 7, decision 6 here); the CI tier runs on every push; the regression suite runs nightly and, informationally, before a release; dispatching Build or Regression by hand still needs the owner's approval. CONTRIBUTING and the README give the same commands. The project-only skills (`implementing-a-cycle`, `planning-a-cycle`, `review-cycle-docs`, `working-on-a-ticket`, with their references) say the same and no longer name the fast tier, the SSH tier or "native CI after merge". No text anywhere asks for the old fast tier or SSH-tier table.

K-7. **The area table** (decision 6): AGENTS.md maps each changed path to its unit-test filter and the integration targets that are that area's own. Every filter in it selects at least one test (checked with `--list`). For an SSH-harness target that takes over about fifteen minutes whole (`mutation_remote`, `cli_remote`), the table names the case filter for the area; the nightly run covers the rest.

K-8. **Cycle 01's obligations**: `e2e` is in the Build workflow's CI suite; the area table selects `e2e` for changes under `tests/support/ssh_*` and for the CLI; whether Cycle 01 took its serial fallback is reflected in the commands; the answers Cycle 01's record steps found (the empty remote's polls, a peer's ticket on its own branch, `comment add` with a protected key) are written into the skills where they differ from them.

K-9. **vh-fdp7z**: its stale AGENTS.md timing line is gone with the old text; a comment on vh-fdp7z says so.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | A green CI run on a push of this branch, its link, and its step times; total under ten minutes on a warm cache, or the gap reported with numbers (K-5). |
| K-2 | One dispatched run of the regression workflow (the owner approves the dispatch), its link and result; each failure in the old suite filed as a follow-on ticket. |
| K-3 | One dispatched Build run with `suite: ci`, `platforms: all` (the owner approves the dispatch), its link and per-platform result; failures filed as follow-on tickets. |
| K-4 | `devenv shell -- sh scripts/check-toolchain.sh` passes locally; each workflow run above shows the step passing. |
| K-5 | The timings in a ticket comment; any tuning with before-and-after numbers. |
| K-6, K-7 | The diff; `grep -rn "fast tier\|SSH tier\|after merge" AGENTS.md .github .agents/skills README.md` finds no rule of the old regime; each K-7 filter's `--list` count in a ticket comment. |
| K-8 | The diff of the Build workflow, the area table and any skill. |
| K-9 | The comment on vh-fdp7z. |
| Gates | The static gates across the whole tree, the toolchain check, `cargo test --locked --test e2e`, the skills drift test if any published skill changed, and `git merge-tree --write-tree HEAD origin/main` clean. |

## Product-Owner Decisions

1. **The Wave's decisions govern** (2026-12-17): Wave 08 decisions 1, 5, 6, 7 and 10 in particular.
2. **A session implements this Cycle** (2026-12-17), not the factory: a factory worker may not change CI files (`src/factory/paths.rs:253-286`), and the Cycle's evidence is real GitHub runs. Rejected: splitting the text work into a factory ticket.
3. **The toolchain is pinned by `packaging/tool-versions.env`** (2026-12-17): the workflows read it as Release does; Devenv keeps its nixpkgs Rust, checked by `scripts/check-toolchain.sh`. Rejected: a `rust-toolchain.toml` with a rust-overlay input for Devenv, and keeping CI on floating `stable`.
4. **A pre-release regression run is information, not a gate** (2026-12-17), as the owner ruled for native Build on 2026-11-23: failing platforms and tests are reported, and become tickets. Rejected: a red run blocking the tag.
5. **The desktop release lint runs nightly and in Build** (2026-12-17), not on every push. Rejected: a second desktop compile in the push job.
6. **"The tests of the code the change touches" are the area's own** (2026-12-17): the touched modules' unit tests and the integration targets an area table names as that area's own; a change to shared infrastructure runs its own unit tests, and transitive breakage is left to the nightly run. Rejected: unit tests only, and every dependent target.
7. **The planning documents are managed documents** (standing owner preference, 2026-11-25).

## Known Limits

- L-1. The CI tier runs on Linux x86_64 only on push; macOS, Windows and Linux aarch64 run only when Build is dispatched.
- L-2. A change can break a target outside its area's own; the nightly run finds it the next morning.
- L-3. The nightly run takes hours until Cycle 03 (the 2026-11-23 Linux run's tests took 212 minutes).
- L-4. GitHub turns off a scheduled workflow in a public repository after 60 days with no activity in it.
- L-5. Devenv's Rust and CI's are the same version but different builds (nixpkgs' from source, rustup's upstream binaries).

## Open Questions

None.

## Notes For Other Records At Approval

- On vh-necew (Cycle 03): the regression command to replace is in `.github/workflows/regression.yml`, the Build workflow's regression suite and AGENTS.md's regime text.
- On vh-fdp7z: K-9's comment, at this Cycle's close.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-17 | Who implements a Cycle that changes CI files | decision | A session (decision 2) | `.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode; `src/factory/paths.rs:253-286` |
| Planning | How Rust is pinned | decision | `packaging/tool-versions.env` and a check (decision 3) | `.github/workflows/build.yml:99-103`; `.github/workflows/release.yml:130-134`; Devenv's `languages.rust` module (`channel` `nixpkgs` takes no version) |
| Planning | Whether the pre-release run gates a release | decision | Information (decision 4) | the owner's ruling of 2026-11-23 |
| Planning | Where the desktop release lint runs | decision | Nightly and Build (decision 5) | `.github/workflows/build.yml:133-136` |
| Planning | How broad "the tests of the code the change touches" is | decision | The area's own (decision 6) | the area research of 2026-12-17 (design F-9) |
| Planning | A push workflow runs on `manyhands/ticket/*` branches, which the factory publishes | settled | Read-only permissions, no secrets (design R-7) | `src/factory/setup.rs:785` |
