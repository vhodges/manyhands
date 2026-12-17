---
id: 01MA2P44YM7ME3PMQ8KDGCG81F
title: 'Wave 08 Cycle 02: CI And The New Test Regime'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 02: CI And The New Test Regime

Ticket: vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`), branch `manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 02 design](../plans/2026-12-17-wave-08-cycle-02-ci-and-regime-design.md). Plan: [Cycle 02 implementation plan](../plans/2026-12-17-wave-08-cycle-02-ci-and-regime-implementation.md). Predecessor: Cycle 01, vh-4nrmr (`01MA27VT2WFKFC4HW19T9J51Q1`), approved 2026-12-17 and queued for the factory; not yet merged.

Status: **approved**, 2026-12-17 (decision 15): revision 3 (Cycle document `2f6727e7`, design `94e1d5de`, plan `bf001680`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. No named edit to an existing test. Execution: inline, by a session (decision 15). Implementation: authorized, 2026-12-17, to start once Cycle 01 has merged (decision 16). Nothing has been run yet.

## Purpose And Authority

Cycle 01 builds the end-to-end journeys. This Cycle makes them, with the static gates, the CI tier that runs on every push (Wave decisions 1 and 5); adds the nightly regression run of the whole suite (Wave decision 6); reworks the Build workflow for dispatched four-platform runs; pins one Rust toolchain; and rewrites AGENTS.md, CONTRIBUTING, the README and the project's skills to the new regime (Wave decision 7).

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (decisions 1 to 10), this document's Product-Owner Decisions, AGENTS.md on main, and [Cycle 01's documents](wave-08-cycle-01-golden-path-e2e.md), whose Notes For Other Records hand this Cycle its obligations (also in a comment on this ticket, 2026-12-17).

## Entry Evidence And Dependency Boundary

- Planned against main `2f36d5cc` (2026-12-17), which holds the Wave 08 document and Cycle 01's approved documents. The ticket's branch has main merged in.
- **Depends on Cycle 01's merge.** The CI tier runs `--test e2e`, which exists only once Cycle 01 merges. Implementation starts after Cycle 01 closes (Task 0).
- Cycle 03 (vh-necew) depends on this Cycle: it switches the regression run to nextest.
- Research on 2026-12-17 (read-only): the Build workflow runs only on dispatch, its last green run was 2026-10-20, and its 2026-11-23 run took 207 to 320 minutes per platform (Windows' test step 299 minutes); its Rust is floating `stable`, which caused every recent lint failure; Release pins Rust 1.98.1 in `packaging/tool-versions.env`; Devenv's Rust is nixpkgs' 1.98.1 today, by its lock, with nothing tying it to the release pin; GitHub dispatches only a workflow whose file is on the default branch.

## Scope

1. A CI workflow on push and pull request, Linux x86_64: the static gates, the CLI's no-GPUI check, the toolchain check and the `e2e` target (K-1).
2. A nightly regression workflow on main, Linux x86_64: every test target, and the desktop release lint (K-2).
3. The Build workflow reworked: dispatched, with a choice of suite (the CI tier, or the regression suite) and of platforms; no release build in front of the tests (K-3).
4. One pinned Rust toolchain, `packaging/tool-versions.env`, read by every workflow this Cycle writes and checked locally (K-4).
5. Build-time measurement and the free remedies of decision 12 (K-5).
6. The new regime written down: AGENTS.md, `.github/CONTRIBUTING.md`, `README.md`, `packaging/README.md`'s Build line and the project-only skills (K-6, K-7).
7. Cycle 01's obligations (K-8) and vh-fdp7z's AGENTS.md line (K-9).

## Explicit Exclusions And Downstream Obligations

- The `e2e` target and its journeys: Cycle 01. This Cycle only runs them.
- nextest, the SSH harness's parallel runner, retries for flaky tests: Cycle 03.
- Fixing failures the first Regression or Build runs find in the old suite, including Build's Windows lint warnings (decision 14): follow-on tickets (Wave decision 6).
- Release: unchanged; it already reads the pinned toolchain.
- Paid remedies (larger runners) and changes to developers' builds (`Cargo.toml` profiles, sccache) for build time: the owner's (decision 12).
- Obligations to Cycle 03: Notes For Other Records.

## Departures From The Ticket

The owner approved departures 1 to 4 on 2026-12-17 (decision 10); departure 5 follows from GitHub's dispatch rule; departure 6 is decision 8.

1. **No separate `cargo check` in CI.** The ticket names it among the static gates; CI runs clippy with the same flags, which checks the same code. It stays a local static gate.
2. **`e2e` runs without `--all-features` in CI.** The ticket's command has it; `e2e` needs only `manyhands-cli`, and `--all-features` would link the desktop binary too.
3. **Not every push runs CI.** Pushes that touch only `.manyhands/`, the planning folders (`docs/Cycles/`, `docs/Waves/`, `docs/plans/`, `docs/PRD/`) or root Markdown, document branches, and tags run none.
4. **Published skills are edited only where Cycle 01 shows one wrong**, with the drift test then; the ticket says every skill and the drift test. No published skill states the old regime.
5. **K-2's evidence before merge comes from Build.** GitHub dispatches only a workflow whose file is on the default branch, so `regression.yml` cannot be dispatched from this branch: before merge, Build's `regression` suite on Linux x86_64 runs the same commands; after merge, the first Regression run on main is recorded.
6. **The CI gate before review-ready** (decision 8) is new to the ticket: it reverses AGENTS.md's 2026-10-17 rule that a Cycle is review-ready on its local gates.

## Required Contract

K-1. **The CI workflow**, `.github/workflows/ci.yml`: runs on every push and pull request except those of departure 3; on Linux x86_64 (`ubuntu-24.04`); with a read-only token, no secrets and a checkout that keeps no credentials (decision 9); it cancels an older run of the same ref, except on main. Two jobs in parallel: **lint** (the toolchain check, `cargo fmt --check`, the CLI's no-GPUI check, `cargo clippy --all-targets --all-features --locked -- -D warnings`) and **e2e** (the toolchain check, `cargo test --locked --test e2e`). Its target is under ten minutes per run on a warm cache (Wave decision 1); decision 12 says what is measured and what may change.

K-2. **The regression workflow**, `.github/workflows/regression.yml`: runs nightly on main and on dispatch; Linux x86_64; read-only; `cargo test --all-features --locked --no-fail-fast` (every target, SSH ones and `e2e` included) with the real-sandbox tests required, then the desktop release lint (`cargo clippy --locked --features desktop --bin manyhands -- -D warnings`, decision 5). A red run is reported to the owner by GitHub; the owner, or a session with the owner's go-ahead, files it as a follow-on ticket (Wave decision 6).

K-3. **The Build workflow**, `.github/workflows/build.yml`: dispatched only, with inputs `suite` (`ci`, the default, or `regression`) and `platforms` (`all`, the default, or one of the four targets). The CI suite runs K-1's steps for the chosen platforms (formatting once, on Linux x86_64) plus the desktop release lint, each test and lint step reporting on its own; the regression suite runs K-2's steps, with the real-sandbox tests required on Linux. No release build. Pinned toolchain, per-job timeouts, no cache saved. It replaces AGENTS.md's matrix-narrowing commits (the ticket's original text, 2026-10-12, asked whether an input could). Before a release the owner dispatches it twice, with `suite: ci` and `suite: regression`, both on all platforms (Wave decision 5: the CI tier on all four platforms before a release; Wave decision 6: the regression suite); the results are information (decision 4), and a Windows regression run may hit GitHub's 360-minute cap until Cycle 03 (decision 11). Build saves and restores no cache: every run is cold.

K-4. **One toolchain.** Each workflow this Cycle writes installs the Rust that `packaging/tool-versions.env` names, read with `scripts/release/workflow.py tools` as Release does (decision 3). A new `scripts/check-toolchain.sh` fails when `rustc` on the path is not that version; it runs in each of those workflows and is a static gate in AGENTS.md, so a `devenv update` that moves Devenv's Rust is caught locally. AGENTS.md says how to move Rust: `packaging/tool-versions.env`, `devenv.lock` and `flake.lock` together.

K-5. **Build time** (decision 12). Before merge: the cold CI run's job times, and a local estimate of the warm run (Task 0). After merge: main's second CI run, the first with a cache, gives the warm number. If the warm run is over ten minutes, a follow-on ticket applies decision 12's free remedies (CI-only Cargo settings, re-measured); anything paid or that changes developers' builds goes to the owner. The Wave's box for build tuning is ticked when the warm number is recorded and is under ten minutes, or the follow-on ticket is filed.

K-6. **The regime, written.** AGENTS.md's Development, Testing Strategy, Native CI and Factory workers sections say:
- between steps, only the tests a step wrote or changed, by exact name;
- at review-ready, the local CI tier (the static gates with the toolchain and no-GPUI checks, and `e2e`) and the area's own tests from K-7's table (Wave decision 7, decision 6);
- a session-run ticket is review-ready only when the latest CI run that covers its last change CI does not ignore is green; for a factory ticket, the person who sets `merge_approved` checks that run first (decision 8);
- the CI tier runs on every push; the regression suite nightly and, as information, before a release; dispatching Build or Regression by hand needs the owner's approval;
- a ticket whose acceptance still names the old fast tier or SSH tier runs the new regime instead, and its review-ready comment says so.
CONTRIBUTING, the README and `packaging/README.md`'s Build line say the same. The project-only skills (`implementing-a-cycle`, `planning-a-cycle`, `review-cycle-docs`, `working-on-a-ticket`, with their references) say the same and no longer name the fast tier, the SSH tier, "local Devenv gates" or "native CI after merge".

K-7. **The area table** (decision 6): AGENTS.md maps each changed path to its unit-test filter and the integration targets that are that area's own, including named case filters for `mutation_remote` and `cli_remote`, which are never run whole at review-ready unless their top-level file (`tests/mutation_remote.rs`, `tests/cli_remote.rs`) changed; a change to one of their module files runs that module's case prefix. A change under `tests/support/` runs the targets that use the changed file (they are that file's own). Every concrete filter in the table selects at least one test (checked with `--list`); the `<module>` and `<area>` templates are exempt.

K-8. **Cycle 01's obligations**: `e2e` is in the Build workflow's CI suite; the area table selects `e2e` for changes under `tests/support/ssh_*`, the transport and the CLI; whether Cycle 01 took its serial fallback is reflected in the commands; the answers Cycle 01's record steps found are written into the published skills where they differ (departure 4); the SSH fixture's inherited Git environment (Cycle 01's L-5) is stated in AGENTS.md's Testing Strategy as a local-run caveat.

K-9. **vh-fdp7z**: its stale AGENTS.md timing line is gone with the old text; a comment on vh-fdp7z says so.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | A green CI run on this branch, its link and job times (cold), and the local warm estimate; after merge, main's second run's times in a comment. A Linux failure of `e2e` itself stops this Cycle for the owner (decision 13). |
| K-2 | Before merge, Build `suite: regression` on Linux x86_64 (with K-3's regression run), its link and result; after merge, the first Regression run on main, dispatched with the owner's approval or nightly, its link. Old-suite failures proposed as follow-on tickets. |
| K-3 | Build `suite: ci`, `platforms: all`, and Build `suite: regression`, `platforms: all`, each dispatched once with the owner's approval; links and per-platform results; failures classified (this Cycle's, `e2e`'s, the old suite's) and proposed as follow-on tickets (decisions 11, 13, 14). |
| K-4 | `devenv shell -- sh scripts/check-toolchain.sh` passes, and fails against a changed pin; each run above shows the step passing. |
| K-5 | The times comments. |
| K-6, K-7 | The diff; `grep -rni -e "fast tier" -e "SSH tier" -e "SSH-tier" -e "local test gate" -e "after merge" -e "native CI" -e "Development table" -e "1 h 36" -e "local Devenv gates" -e "test list" AGENTS.md .github README.md packaging/README.md .agents/skills skills` finds no rule of the old regime; each K-7 filter's `--list` count in a ticket comment. |
| K-8 | The diff of the Build workflow, the area table, AGENTS.md's caveat and any skill. |
| K-9 | The comment on vh-fdp7z. |
| Gates | The static gates across the whole tree with the toolchain and no-GPUI checks; `cargo test --locked --test e2e`; the skills area's own tests (`--lib skills::`, `--test cli skills::`) and, if a published skill changed, the drift test; the latest CI run green (decision 8); `git merge-tree --write-tree HEAD origin/main` clean. |

## Product-Owner Decisions

1. **The Wave's decisions govern** (2026-12-17): Wave 08 decisions 1, 5, 6, 7 and 10 in particular.
2. **A session implements this Cycle** (2026-12-17), not the factory: a factory worker may not change CI files (`src/factory/paths.rs:253-286`), and the Cycle's evidence is real GitHub runs. Rejected: splitting the text work into a factory ticket.
3. **The toolchain is pinned by `packaging/tool-versions.env`** (2026-12-17): the workflows read it as Release does; Devenv keeps its nixpkgs Rust, checked by `scripts/check-toolchain.sh`. Rejected: a `rust-toolchain.toml` with a rust-overlay input for Devenv, and keeping CI on floating `stable`.
4. **A pre-release regression run is information, not a gate** (2026-12-17), as the owner ruled for native Build on 2026-11-23. Rejected: a red run blocking the tag.
5. **The desktop release lint runs nightly and in Build** (2026-12-17), not on every push. Rejected: a second desktop compile in the push job.
6. **"The tests of the code the change touches" are the area's own** (2026-12-17): the touched modules' unit tests and the integration targets an area table names as that area's own; transitive breakage is left to the nightly run. Rejected: unit tests only, and every dependent target.
7. **The planning documents are managed documents** (standing owner preference, 2026-11-25).
8. **A green CI run gates review-ready** (2026-12-17): for a session-run ticket, the latest CI run that covers its last change CI does not ignore must be green before review-ready; for a factory ticket, whose branch the dispatcher publishes only after `review_ready`, the person who sets `merge_approved` checks that run first. Rejected: green CI before the merge only, and CI as information.
9. **CI runs on every pushed branch, locked down** (2026-12-17), agent-written ticket branches included: a read-only token, no secrets, no persisted credentials, document branches skipped. A fork's pull request also gets GitHub's forced read-only token and no secrets; the repository asks approval only of first-time contributors (`gh api repos/vhodges/manyhands/actions/permissions/fork-pr-contributor-approval`). Rejected: CI on main and pull requests only.
10. **The departures 1 to 4 are approved** (2026-12-17).
11. **Windows' regression may exceed GitHub's cap** (2026-12-17): a Known Limit; Build `suite: regression`, `platforms: all` is dispatched once as information, and a Windows timeout is Cycle 03's to fix. Rejected: Linux-only regression evidence before Cycle 03.
12. **Build time: free fixes, then ask** (2026-12-17). The CI tier runs as two parallel jobs from the start; if the warm run is over ten minutes, CI-only Cargo settings may be tried and measured; anything paid or that changes developers' builds goes to the owner. Before merge the cold time and a local estimate are recorded; main's second run after merge gives the warm number. Rejected: asking before any change.
13. **A failure of `e2e` itself**: on Linux in the CI tier it stops this Cycle for the owner; on macOS, Windows or Linux aarch64 in Build it becomes a follow-on ticket against `e2e` (2026-12-17). Rejected: every `e2e` failure a follow-on ticket.
14. **Build's Windows lint warnings are a follow-on ticket** (2026-12-17): ten Windows-only `dead_code` warnings in `src/repository/transport/agent.rs` (Release run 49791003210's Windows log, each printed twice). This Cycle changes no Rust; Build's steps report independently, so Windows' `e2e` still runs. Rejected: fixing them in this Cycle.
15. **Approved** (2026-12-17): the three documents at revision 3, with no named edit to an existing test; execution inline, by a session.
16. **Implementation authorized** (2026-12-17), to start once Cycle 01 (vh-4nrmr) has merged.

## Known Limits

- L-1. The CI tier runs on Linux x86_64 only on push; macOS, Windows and Linux aarch64 run only when Build is dispatched.
- L-2. A change can break a target outside its area's own; the nightly run finds it the next morning.
- L-3. The nightly run takes hours until Cycle 03 (the 2026-11-23 Linux run's tests took 212 minutes without `--all-features`).
- L-4. GitHub turns off a scheduled workflow in a public repository after 60 days with no activity in it.
- L-5. Devenv's Rust and CI's are the same version but different builds (nixpkgs' from source, rustup's upstream binaries).
- L-6. A Windows regression run may exceed GitHub's 360-minute cap until Cycle 03 (decision 11).
- L-7. `Swatinem/rust-cache` never caches this crate itself, so every CI run re-lints and rebuilds it; the ten-minute target rests on that compile.
- L-8. A factory ticket's CI run happens after `review_ready`, when the dispatcher publishes it (decision 8).

## Open Questions

None.

## Notes For Other Records

- **At approval:** promote this Cycle's three documents to main (the owner sees each preview).
- **On vh-necew (Cycle 03), at approval:** the regression command to replace is in `.github/workflows/regression.yml`, Build's regression suite and AGENTS.md; nextest must install on all four platforms within the workflows' read-only permissions; revisit, once SSH cases run in parallel, the big-target rule of K-7 (whether `mutation_remote` and `cli_remote` can run whole at review-ready), the 345- and 120-minute timeouts, and Windows' cap (L-6).
- **On vh-fdp7z, at this Cycle's close:** K-9's comment.
- **After the close:** main's second CI run's times (K-5), the first Regression run on main (K-2), and Cycle 02's boxes in the Wave 08 document.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-17 | Who implements a Cycle that changes CI files | decision | A session (decision 2) | `.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode; `src/factory/paths.rs:253-286` |
| Planning | How Rust is pinned | decision | `packaging/tool-versions.env` and a check (decision 3) | `.github/workflows/build.yml:99-103`; `.github/workflows/release.yml:130-134`; Devenv's `languages.rust` module |
| Planning | Whether the pre-release run gates a release | decision | Information (decision 4) | the owner's ruling of 2026-11-23 |
| Planning | Where the desktop release lint runs | decision | Nightly and Build (decision 5) | `.github/workflows/build.yml:133-136` |
| Planning | How broad "the tests of the code the change touches" is | decision | The area's own (decision 6) | the area research of 2026-12-17 (design F-9) |
| Review round 1, source and feasibility, at revision 1 | 1 Blocking, 9 Important, 11 Minor | settled, except four owner questions | Blocking: Regression cannot be dispatched before merge (departure 5). Important: Windows lint warnings (decision 14) and independent steps; `paths-ignore` narrowed to what no build reads (F-12); the area table's missing own targets and rows; the desktop row's `desktop-test-support`; warm-cache timing (decision 12); factory CI gate (decision 8); a Markdown-only head (the "latest run covering the last change" wording); `actionlint` for the YAML; Windows' cap (decision 11). Minor: CRLF in the script, `python3` and `setup-python`, the matrix shape, `cache-on-failure`, Build's sandbox variable, step conditions, tags and main's concurrency, citations, `gh run watch`, the skills area's own tests, the filter template | the reviewer's report; GitHub's `workflow_dispatch` documentation; Release run 49791003210 |
| Review round 1, contract and consistency, at revision 1 | 2 Blocking, 10 Important, 12 Minor | settled, except nine owner questions | Blocking: the CI gate (decision 8) and one rule for big SSH targets (K-7, named filters). Important: departures recorded; the local CI tier with the no-GPUI check; the area table's gaps; the desktop row and its release lint; warm-cache evidence (decision 12); `e2e` failure ownership (decision 13); pre-release evidence (decision 11); departure 5; Cycle 01's L-5 (K-8); Task 5 split and the skills area's tests. Minor: the target count, the `grep`, document promotion and the Wave boxes, Cycle 03's obligations, who files a red night, document branches, Build's cache, `persist-credentials`, moving Rust, a transition rule for open tickets, the ticket's original open point, an execution ledger | the reviewer's report |
| Review round 1, owner questions | The CI gate, the trust model, the departures, Windows' cap, build time, `e2e` failures, Windows' lint | decision | Decisions 8 to 14 | the owner's answers in chat |
| Review round 2, scoped re-review, at revision 2 | 0 Blocking, 2 Important, 14 Minor | settled | All applied in revision 3: the CI suite on all platforms before a release (K-3, Wave decision 5); the case filters' missing closure, transport and remote cases and the true count left to the nightly run; the big targets' own-file rule; rows for `docs/RFC/`, `docs/research/`, `scripts/release/`, `editor_feasibility`, `examples/`, `assets/`; the desktop row's `startup_reporting::tests` and the templates' exemption; the real-sandbox note's wording and a case-insensitive `grep`; the Windows warning count; the timing range; one skills filter; Build without a cache and with `persist-credentials: false`; a way out of a red or missing CI run; decision 9's fork wording; `e2e` once at review-ready; Task 0's estimate; K-5 aligned with the plan; the bind-file mapping; the File Map; the departures' header | the reviewer's report; `tests/mutation_remote/c5_made_ready.rs:1-3`; `release.yml:142-144` |
| Approval, 2026-12-17 | The documents, the execution method and implementation | decision | Decisions 15 and 16 | the owner's answer in chat |
