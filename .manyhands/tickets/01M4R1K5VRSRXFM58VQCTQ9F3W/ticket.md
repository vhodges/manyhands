---
slug: vh-x0fx2
deps:
- 01MA27VT2WFKFC4HW19T9J51Q1
cycle: '02'
wave: '08'
id: 01M4R1K5VRSRXFM58VQCTQ9F3W
title: 'Wave 08 Cycle 02: CI and the new test regime'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-18T10:36:54Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 08 Cycle 02 (docs/Waves/wave-08-fast-feedback.md). The Wave has no PRD or RFC: the owner's decisions of 2026-12-17, recorded in the Wave document (decisions 1 to 8), are the design authority. Depends on Cycle 01 (vh-4nrmr), whose `e2e` target the CI tier runs.

Filed on 2026-10-12 as "Shorten the native CI feedback loop", proposing a `critical | full` scope input for the Build workflow. Rewritten on 2026-12-17 as this Cycle (decision 8): the owner chose a CI tier of the static gates and the end-to-end journeys instead of a critical subset of the old suite.

Today: the Build workflow (`.github/workflows/build.yml`) runs only on dispatch. It builds release binaries, then runs `--lib`, 36 integration targets and `--bin manyhands-cli` in one debug `cargo test` step, then lints and tests the desktop. Its Rust is unpinned stable, while the release workflow pins 1.98.1 (`packaging/tool-versions.env`), and every recent lint failure came from a new clippy lint. The last run (2026-11-23) took 226 to 320 minutes per platform; the last green run was 2026-10-20. No job has a timeout.

Scope:

- A CI workflow on push and pull request, Linux x86_64 only (decision 5): the static gates (`cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -D warnings`, `cargo check --all-features --locked`), the `scripts/check-cli-no-gpui.sh` check and `cargo test --all-features --locked --test e2e`, with caching, in under ten minutes.
- A nightly regression workflow on main, Linux x86_64, that runs every test target (decision 6), and the Build workflow reworked to run the CI tier on all four platforms on dispatch and before a release, with no release build in front of the tests.
- One pinned Rust toolchain shared by CI and release, and explicit job timeouts.
- Build time: Cargo profile changes, such as dropping dependencies' debug info, if CI's measured timings show linking or compiling dominates (decision 10, moved here from Cycle 01).
- The new regime written down (decisions 1 and 7): AGENTS.md's Development, Testing Strategy, Native CI and Factory workers sections; `.github/CONTRIBUTING.md`; the published skills under `skills/` and their installed copies, and the project-only skills (`implementing-a-cycle`, `planning-a-cycle`, `working-on-a-ticket`, `review-cycle-docs`). The SSH-tier path table becomes a table from changed paths to the tests of that code.
- vh-fdp7z's stale AGENTS.md timing line, replaced by the new text.

Out of scope: the `e2e` target itself (Cycle 01); nextest and the SSH harness's parallel runner (Cycle 03), which changes the regression command once it lands.

Acceptance:

- The CI workflow runs green on a push of this Cycle's branch, in under ten minutes, with the timings recorded; or the gap is reported with numbers.
- One dispatched run of the reworked Build workflow, with the owner's approval as AGENTS.md requires, and one run of the regression workflow, each with its result recorded. A failure in the old suite found there becomes a follow-on ticket (decision 6) and does not hold this Cycle.
- AGENTS.md, CONTRIBUTING and every skill name the new regime, and no text still asks for the old fast tier or SSH path table; the skills drift test passes.
- The static gates pass. Reviewed and closed.

Plan it with the planning-a-cycle skill against current main, once Cycle 01's plan fixes the `e2e` command.