---
id: 01MA2P4Q7HZVAYG4YEJARAH3XW
title: 'Wave 08 Cycle 02 Design: CI And The New Test Regime'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 02 Design: CI And The New Test Regime

Ticket: vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`). Cycle document: [Cycle 02](../Cycles/wave-08-cycle-02-ci-and-regime.md). Plan: [Cycle 02 implementation plan](2026-12-17-wave-08-cycle-02-ci-and-regime-implementation.md).

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-9 is built: three workflow files, one script, and text. It changes no Rust code and no test. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `2f36d5cc` (2026-12-17). Cycle 01's `e2e` target is described from its approved design; it is not on main yet.
- "The CI tier" is K-1's steps. "The regression suite" is every test target with `--all-features`.
- Ruling numbers R-n are this design's.

## Baseline Facts

F-1. **Build today** (`.github/workflows/build.yml`): `workflow_dispatch` only (`:3-5`); four-entry matrix, `fail-fast: false` (`:15-33`); Linux apt packages (`:37-56`, including `bubblewrap`, `passt`, `iproute2` for the real-sandbox tests); the AppArmor user-namespace sysctl (`:58-63`); macOS `brew install git openssl@3` with `OPENSSL_DIR` (`:65-71`); a PowerShell check of Git's helpers and Windows Perl and OpenSSL (`:73-97`); `dtolnay/rust-toolchain@stable` with clippy (`:99-103`); `Swatinem/rust-cache@v2`, key the target (`:105-109`); a release build and its check (`:111-124`); one `cargo test` of `--lib`, 36 targets and `--bin manyhands-cli`, without `--all-features` (`:126-127`); `sh scripts/check-cli-no-gpui.sh` (`:129-131`); the desktop release lint `cargo clippy --locked --target … --features desktop --bin manyhands -- -D warnings`, deliberately not `--all-features` (`:133-136`); `cargo test … --features desktop-test-support --bin manyhands` (`:138-139`). No timeouts, no `env`.

F-2. **Release's toolchain** (`.github/workflows/release.yml`): `python -B scripts/release/workflow.py tools` (`:99-101`, id `tools`) writes `rust=` and `cargo-about=` to `GITHUB_OUTPUT` from `packaging/tool-versions.env` (`scripts/release/workflow.py:20-36`, `:102-108`: the `tools` stage needs only `GITHUB_OUTPUT`); `dtolnay/rust-toolchain@master` with `toolchain: ${{ steps.tools.outputs.rust }}` (`:130-134`); rust-cache key `release-<target>-<rust>` (`:136-140`). `packaging/tool-versions.env` holds `RUST_VERSION=1.98.1`.

F-3. **Devenv's Rust**: `devenv.nix:51` sets only `languages.rust.enable = true`, so the toolchain is nixpkgs' (`channel` `nixpkgs`, which takes no `version`), from `devenv.lock`'s nixpkgs: `rustc 1.98.1` today; its `cargo --version` prints `1.98.0` though the package is 1.98.1. `flake.nix` pins its own nixpkgs and `packaging/nix/package.nix:42-43` asserts `rustc.version == RUST_VERSION`.

F-4. **The repository on GitHub**: public; default branch `main`, unprotected; Actions enabled for all actions, default token permissions read; no scheduled workflow exists; release caches use 3.2 GB of the repository's cache (`gh api repos/vhodges/manyhands/actions/cache/usage`, 2026-12-17).

F-5. **The factory's CI rule**: `factory setup` has the owner confirm that the remote runs "no CI with the repository's secrets or a write token on `manyhands/ticket/*` branches" (`src/factory/setup.rs:785`); the dispatcher publishes ticket branches before review.

F-6. **The CLI's no-GPUI check** (`scripts/check-cli-no-gpui.sh`) runs `cargo tree` only: no build.

F-7. **Features**: `desktop`, `desktop-test-support` (`desktop` plus GPUI Kit's test support) and `editor-probe` (`desktop`) (`Cargo.toml:9-13`); `--all-features` builds the `editor_feasibility` target (`:107-110`) and the desktop binary. `cargo test --test <target>` builds every binary target whose features are enabled, so `--all-features --test e2e` also links the desktop binary.

F-8. **Cycle 01's target** (its approved design): `tests/e2e.rs`, a libtest target, five journeys in parallel; it needs only `manyhands-cli` and `git`; it is in AGENTS.md's fast-tier list, or, under its decision 7's serial fallback, a `harness = false` SSH-harness target. Its review-ready comment on vh-4nrmr reports its record steps' answers and its measurements.

F-9. **The area research** (2026-12-17, read-only): the integration targets and their areas, from each target's imports and header (the table in Part E). Six SSH targets compile the library's source themselves (`#[path = "../src/lib.rs"] mod production`). `tests/support/mod.rs` is mounted by most fast targets, `cli_remote` and `remote_observation`; `ssh_harness.rs`, `ssh_privacy.rs` and `ssh_remote.rs` by every SSH target and by `e2e`.

F-10. **The old regime's text**, which K-6 replaces: AGENTS.md `:28-30` (native runners may run Cargo directly), `:37-44` (static gates, the sandbox note), `:45-91` (the local test gate, the fast-tier list, the SSH table, desktop and narrowing notes), `:95-153` (Testing Strategy), `:155-180` (Native CI), `:246-262` (Factory workers); `.github/CONTRIBUTING.md:23-30`; `README.md:17-22`; `.agents/skills/implementing-a-cycle/SKILL.md:3, 9, 71-78`; its `references/verification-and-delivery.md:9-23, 44-46, 56, 58-86`; `.agents/skills/planning-a-cycle/SKILL.md:106-111, 132`; its `references/approval-and-handoff.md:62, 71-72` and `references/reviewer-briefs.md:48, 57, 85`; `.agents/skills/review-cycle-docs/SKILL.md:30` and `references/review-matrix.md:13, 15`; `.agents/skills/working-on-a-ticket/SKILL.md:126-137, 276-297, 342` and `references/formats.md:50, 79, 107-110`. The published skills hold no regime text but `skills/manyhands-factory/SKILL.md:249`, which stays true. The skills drift test, `skills::tests::installed_skills_of_this_repository_match_the_published_set` (`src/skills_tests.rs:202`), compares only the published skills.

## Part A: The CI Workflow (K-1)

`.github/workflows/ci.yml`:

```yaml
name: CI

on:
  push:
    paths-ignore: ['**/*.md', 'docs/**', '.manyhands/**']
  pull_request:
    paths-ignore: ['**/*.md', 'docs/**', '.manyhands/**']

permissions:
  contents: read

concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: true

jobs:
  ci:
    name: CI tier (Linux x86_64)
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v4
      - name: Install Linux build dependencies
        run: |
          sudo apt-get update
          sudo apt-get install --yes --no-install-recommends git openssl \
            libasound2-dev libfontconfig-dev libglib2.0-dev libgtk-3-dev \
            libssl-dev libvulkan-dev libwayland-dev libx11-xcb-dev \
            libxkbcommon-x11-dev pkg-config
      - name: Read the pinned tools
        id: tools
        run: python -B scripts/release/workflow.py tools
      - name: Install the pinned Rust
        uses: dtolnay/rust-toolchain@master
        with:
          toolchain: ${{ steps.tools.outputs.rust }}
          components: clippy, rustfmt
      - name: Check the toolchain
        run: sh scripts/check-toolchain.sh
      - name: Cache Cargo
        uses: Swatinem/rust-cache@v2
        with:
          key: ci-${{ steps.tools.outputs.rust }}
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - name: Format
        run: cargo fmt --check
      - name: Check the CLI has no GPUI dependency
        run: sh scripts/check-cli-no-gpui.sh
      - name: Lint
        run: cargo clippy --all-targets --all-features --locked -- -D warnings
      - name: End-to-end journeys
        run: cargo test --locked --test e2e
```

The apt list is Build's without the sandbox packages (R-3). The last step has no `--all-features` (R-2).

## Part B: The Regression Workflow (K-2)

`.github/workflows/regression.yml`:

```yaml
name: Regression

on:
  schedule:
    - cron: '17 5 * * *'
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: regression-${{ github.ref }}
  cancel-in-progress: false

jobs:
  regression:
    name: Regression suite (Linux x86_64)
    runs-on: ubuntu-24.04
    timeout-minutes: 345
    env:
      MANYHANDS_REQUIRE_SANDBOX: "1"
    steps:
      # checkout; Build's full Linux apt list (with bubblewrap, passt, iproute2);
      # Build's AppArmor user-namespace step; the pinned tools, Rust (clippy) and
      # the toolchain check as in ci.yml; rust-cache with
      # key: regression-<rust>, save-if: github.ref == 'refs/heads/main'.
      - name: Every test target
        run: cargo test --all-features --locked --no-fail-fast
      - name: Lint the desktop release build
        if: ${{ !cancelled() }}
        run: cargo clippy --locked --features desktop --bin manyhands -- -D warnings
```

A dispatched run on another branch is allowed (it shows a branch's regression result) but saves no cache. GitHub notifies the owner of a failed scheduled run; AGENTS.md says a red night becomes a follow-on ticket (Part F).

## Part C: The Build Workflow (K-3)

`.github/workflows/build.yml` keeps its name, its platform steps (F-1: apt and sysctl on Linux, brew on macOS, the PowerShell checks) and its four matrix entries, and changes:

- **Inputs.** `workflow_dispatch.inputs.suite` (`type: choice`, `ci` or `regression`, default `ci`) and `platforms` (`type: choice`, `all`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin`, default `all`).
- **The matrix from the input.** A first job, `matrix`, on `ubuntu-24.04`, writes the chosen entries as JSON to its output (`python -c` or `jq` over the four entries); the build job reads it with `strategy.matrix: ${{ fromJSON(needs.matrix.outputs.include) }}`, `fail-fast: false`.
- **Timeouts.** `timeout-minutes: ${{ inputs.suite == 'regression' && 345 || 120 }}`.
- **Toolchain.** The pinned tools, `dtolnay/rust-toolchain@master` with `toolchain`, `targets: ${{ matrix.target }}` and `components: clippy, rustfmt`, and the toolchain check (`shell: bash`, so Windows runs it in Git's bash).
- **Cache.** `key: build-${{ matrix.target }}-${{ inputs.suite }}-${{ steps.tools.outputs.rust }}`, `save-if: ${{ github.ref == 'refs/heads/main' }}`.
- **No release build** and no release-binary check (R-8).
- **CI suite** (`if: inputs.suite == 'ci'`): `cargo fmt --check` on `x86_64-unknown-linux-gnu` only; `sh scripts/check-cli-no-gpui.sh`; `cargo clippy --all-targets --all-features --locked --target <t> -- -D warnings`; `cargo test --locked --target <t> --test e2e`; the desktop release lint.
- **Regression suite** (`if: inputs.suite == 'regression'`): `cargo test --all-features --locked --no-fail-fast --target <t>`; the desktop release lint (`if: ${{ !cancelled() }}`).
- The old "Test headless credential and platform contracts" and "Test the desktop" steps go: the regression suite runs every target with `--all-features`, which includes `desktop-test-support` and the desktop binary's tests.

## Part D: The Toolchain Check (K-4)

`scripts/check-toolchain.sh`:

```sh
#!/bin/sh
# Fails when the Rust on PATH is not the one packaging/tool-versions.env pins,
# which every workflow installs and Devenv's lock must match.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
pinned=$(sed -n 's/^RUST_VERSION=//p' "$root/packaging/tool-versions.env")
actual=$(rustc --version | cut -d ' ' -f 2)
if [ "$actual" != "$pinned" ]; then
  echo "rustc $actual is not the pinned $pinned (packaging/tool-versions.env)." >&2
  echo "Install the pinned Rust, or after a devenv update, update the pin and the release together." >&2
  exit 1
fi
```

It compares `rustc` only: Devenv's `cargo --version` prints `1.98.0` for the 1.98.1 package (F-3). AGENTS.md's static gates gain `devenv shell -- sh scripts/check-toolchain.sh` (Part F).

## Part E: The Area Table (K-7)

AGENTS.md's table, from F-9, holding each area's own tests only (decision 6). The plan's Task 5 checks every filter with `--list` and corrects a filter that selects nothing; it does not widen the table.

| Changed path | Unit tests | The area's own integration targets |
| --- | --- | --- |
| `src/runtime.rs`, `src/lib.rs` | `--lib runtime::` | `e2e` |
| `src/canonical.rs`, `src/canonical/` | `--lib canonical::` | `canonical_foundation` |
| `src/results.rs` | `--lib results::` | `mutation_contract`, `read_contract` |
| `src/forge.rs` | `--lib forge::` | none |
| `src/skills.rs`, `skills/`, `.agents/skills/` | `--lib skills::` | `--test cli skills::` |
| `src/drafts/` | `--lib drafts::` | `drafts` |
| `src/factory/` | `--lib factory::` | `--test cli factory::` |
| `src/repository.rs`, other files directly under `src/repository/` | `--lib repository::<module>` for each touched module; `repository::tests` for `repository.rs` | `discovery_rebuild` for `discovery.rs`; `recovery_foundation_gate` and `journal_rejection` for `recovery.rs` |
| `src/repository/mutation/` | `--lib repository::mutation::` | `mutation_contract`, `mutation_replay`; a verb's `bind/<verb>.rs` also takes that verb's row |
| `src/repository/read/` | `--lib repository::read::` | the `read_*` targets of the reads changed |
| `src/repository/keys/` | `--lib repository::keys::` | `key_material`, `key_storage`, `session_credentials`, `shared_key_registry`, `read_credentials`, `ssh_transport` |
| `src/repository/transport/` | `--lib repository::transport::` | `ssh_transport`, `ssh_fixture`, `remote_observation`, `e2e` |
| `src/repository/remote/` | `--lib repository::remote::` | `remote_reservation`, `remote_observation`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery` |
| `src/repository/local_sync/`, `src/repository/integration/` | `--lib repository::local_sync::`, `--lib repository::integration::` | `remote_synchronization`, `remote_merge_recovery` |
| `src/repository/closure/` | `--lib repository::closure::` | `ticket_closure` |
| `src/repository/promotion/` | `--lib repository::promotion::` | `document_promotion` |
| `src/repository/comment_publication*` | `--lib repository::comment_publication` | `comment_publication`, `read_comments` |
| `src/repository/context_retirement/` | `--lib repository::context_retirement::` | `--test mutation_confirmation retirement::`, `--test cli retirement::` |
| `src/repository/setup/` | `--lib repository::setup::` | `repository_enablement` |
| `src/repository/bridges/` | `--lib repository::bridges::` | `mutation_bridges` |
| `src/bin/manyhands-cli.rs`, `src/bin/manyhands-cli/` | `--bin manyhands-cli` | `cli`, `e2e`; for a remote verb, that verb's `cli_remote` cases by filter |
| `src/desktop/`, `src/main.rs`, `src/startup_reporting.rs` | `--features desktop --bin manyhands desktop::<area>::` | none |
| `tests/support/ssh_*` | none | `e2e` and every SSH-harness target |
| other files under `tests/support/` | none | the targets that use the changed helper (`grep` its name) |
| a target's own files under `tests/` | none | that target's changed modules, by filter |
| `.github/`, `scripts/`, `devenv.nix`, `devenv.lock` | none | the CI run on push; the toolchain check for Devenv files |

`mutation_remote` (811 cases, about 52 minutes) and `cli_remote` (about 13 minutes) are each a whole area of their own in no row: a change is checked with their cases for its verb or area by name filter, when the implementer knows them, and otherwise left to the nightly run (R-11).

## Part F: The Regime Text (K-6)

AGENTS.md says, in its own words and wrapping, the following; this is the normative content.

**Development.** Run Cargo through Devenv (the native-runner exception becomes "GitHub Actions runners run Cargo directly"). The static gates: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings` and `sh scripts/check-toolchain.sh`, each through Devenv. The real-sandbox note stays. Then:

1. **The CI tier**, on every push, by the CI workflow, and locally at review-ready: the static gates and `devenv shell -- cargo test --locked --test e2e`.
2. **The area's own tests**, at review-ready: Part E's table, through Devenv with `--all-features --locked`. When unsure whether a change reaches an area, include it.
3. **The regression suite**: `cargo test --all-features --locked --no-fail-fast`, every target. It runs nightly on main and, before a release, on all four platforms through Build; nobody runs it for a ticket.

The old "local test gate", the fast-tier list, the SSH-tier table, the desktop and narrowing notes, and the "stopgap" sentence go (vh-fdp7z's timing line with them, K-9). A new integration target is added to Part E's table, under its area.

**Testing Strategy.** "When to run what" keeps between-step runs by exact name, "never a whole SSH target between steps", "don't rerun green tests on an unchanged tree", the 15-minute stop and recording runs in the ticket; "the fast and SSH tiers run once at review-ready" becomes "the CI tier and the area's own tests run once at review-ready". "Where a new test goes" is unchanged, and gains: a new end-to-end journey goes in `e2e` only for a flow a person uses that no journey covers.

**Native CI** becomes **CI**: the CI workflow runs on every push and pull request and must be green before review-ready (its run is the CI tier's evidence on Linux); the regression workflow runs nightly, and a red night is filed as a follow-on ticket by whoever reads it, not held against the Cycle that merged last; Build runs only when dispatched, with `--field suite=ci|regression` and `--field platforms=…` (`gh workflow run build.yml --ref <branch> --field suite=regression`), and each dispatch of Build or Regression needs the owner's approval; before a release the owner dispatches Build with the regression suite, and its result is information (decision 4); when one platform fails, dispatch Build with that platform only, fix, run the affected tests locally, dispatch it again, then once with `all`; there are no matrix-narrowing commits.

**Factory workers.** The implementer, at `review_ready`, runs the CI tier and the area's own tests (it may skip SSH-harness targets of over about fifteen minutes, naming them; the nightly runs them); the reviewer as today; the closer runs the static gates and `git merge-tree`, and the area's tests again only if main brought code since the review; "the full suite and native CI run after merge" becomes "the regression suite runs nightly". "Never dispatch native CI or push" becomes "never dispatch a workflow or push".

**CONTRIBUTING and the README** give the static gates, `cargo test --locked --test e2e`, and a pointer to AGENTS.md for the area table, instead of a bare `cargo test --all-features --locked`.

**The project-only skills** (F-10's lines): each says "the CI tier and the area's own tests at review-ready", not the fast tier and SSH table; "a Cycle is review-ready when the CI run on its branch is green and its gates pass", not "on its local Devenv gates; native CI after merge"; "add a new test target to AGENTS.md's area table", not "to the CI workflow's test list"; the native-CI-after-merge procedure in `verification-and-delivery.md` becomes the CI section's dispatch procedure; `working-on-a-ticket`'s "SSH targets alone take about 1 h 36 min" goes.

## Part G: Cycle 01's Obligations (K-8)

- Build's CI suite runs `--test e2e` (Part C).
- Part E selects `e2e` for `tests/support/ssh_*`, the transport and the CLI.
- If Cycle 01 took its serial fallback, `e2e` is an SSH-harness target: Part E's rows still name it, and the CI command is unchanged (`cargo test --locked --test e2e`).
- For each record step whose answer differs from a skill (Cycle 01's review-ready comment), the skill that states it (`manyhands-getting-started` step 6, `manyhands-comments`, `manyhands-polling-and-index`) is corrected under `skills/`, the installed copies refreshed with `skills install --target agents --scope project --confirm`, and the drift test run.

## Testing

No Rust code changes, so the static gates and the CI tier are the Rust evidence. The workflows are tested by running them: CI on a push of the branch (automatic), Regression and Build by dispatch with the owner's approval. A published skill changed under Part G runs the skills drift test by exact name. Part E's filters are checked with `--list`.

## Named Edits To Pre-Existing Tests

None.

## Document Amendments

- AGENTS.md, CONTRIBUTING, the README and the project-only skills: Part F.
- Published skills: only Part G's corrections, if any.
- Wave 08 document: Cycle 02's boxes ticked after the close.

## Rulings

R-1. **The CI tier's evidence is the CI run.** A green CI run on the branch's head is what review-ready needs on Linux; locally the implementer runs the same commands. Cost if wrong: none extra; the local run stays.

R-2. **`e2e` without `--all-features` in CI.** It needs only `manyhands-cli` (F-8), and `--all-features` would link the desktop binary too (F-7). Clippy still compiles everything with `--all-features` in check mode. Cost if wrong: `e2e` compiled under other features than the lint; both are compiled anyway.

R-3. **The CI job installs no sandbox packages and sets no sysctl**: no CI-tier step starts a sandbox. Cost if wrong: none; `e2e` starts none.

R-4. **`paths-ignore`.** A push that changes only Markdown, `docs/` or `.manyhands/` (a ticket status or comment, a document) runs no CI: nothing the CI tier checks changed. Cost if wrong: a skill-only change is not linted, which nothing lints anyway; the nightly runs the skills drift test.

R-5. **Caches are saved only from main**, keyed per workflow and Rust version: ticket branches read main's cache and add none, so the repository's 10 GB cache holds a few entries (F-4). Cost if wrong: a cold first run on a branch whose dependencies changed.

R-6. **Concurrency.** CI cancels an older run of the same ref; Regression does not cancel. Cost if wrong: none.

R-7. **Read-only, no secrets.** Every new workflow has `permissions: contents: read` and uses no secret, which keeps the factory's CI rule for ticket branches (F-5). Release keeps its secrets, dispatch-only on main.

R-8. **No release build in Build.** Release builds the binaries; Build tests. Cost if wrong: a release-only build failure is found by Release, not Build.

R-9. **The nightly requires the sandbox** (`MANYHANDS_REQUIRE_SANDBOX=1`, as Devenv does), so the real-sandbox tests run, not skip, on the runner Build already prepares for them. If the first run shows the runner cannot start one, the variable becomes `0` with a ticket comment saying why. Cost if wrong: one red night.

R-10. **Build-time tuning in the workflow first** (K-5): CI-only `env` such as `CARGO_PROFILE_DEV_DEBUG: line-tables-only` changes nothing a developer builds; a `Cargo.toml` profile change waits for the owner.

R-11. **Big SSH targets by filter.** `mutation_remote` and `cli_remote` are run for an area by case-name filter, or left to the nightly; never whole at review-ready unless the change is to their own files.

R-12. **Dispatching needs approval.** A push runs CI with no approval; dispatching Build or Regression by hand needs the owner's approval each time, as AGENTS.md says of Build today.

R-13. **The cron**, 05:17 UTC daily: off the hour, since GitHub delays scheduled runs most at the top of the hour. The owner can move it.

## Unverified

- U-1. The CI run's time (K-1, K-5): measured in Task 2.
- U-2. That Build's apt list is enough for `clippy --all-features` (it has been enough for `cargo build --features desktop,editor-probe`).
- U-3. That the desktop binary's tests run headless on the Linux runner under `--all-features` (Build's "Test the desktop" step never ran: F-1).
- U-4. That the runner starts the real sandbox with Build's packages and sysctl (R-9).
- U-5. That the nightly finishes inside 345 minutes (the 2026-11-23 Linux run's tests took 212 minutes without `--all-features`).
- U-6. That `sh scripts/check-toolchain.sh` runs in Git's bash on the Windows runner.

Each is settled by the first runs; a failure that is the old suite's is a follow-on ticket (Wave decision 6), and one that is this Cycle's workflow is fixed here.

## Alternatives Rejected

- **A `rust-toolchain.toml`** with a rust-overlay input: decision 3.
- **The CI tier on four platforms on every push**: Wave decision 5.
- **Keeping matrix-narrowing commits**: the `platforms` input does the same with no commit.
- **A separate workflow for the pre-release run**: Build's `regression` suite is that run.
- **`cargo check` in CI**: clippy with the same flags already checks everything.

## Risks

- **The first nightly is red** with old failures (the Windows and macOS lib failures of 2026-11-23, the known load flakes). Expected; they become tickets.
- **The CI run exceeds ten minutes** on a cold cache, after a dependency change. The target is a warm cache; K-5's tuning is the remedy.
- **A Cycle's own area misses a break** in another area's target (L-2). The nightly run is the backstop.
