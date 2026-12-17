---
id: 01MA2P4Q7HZVAYG4YEJARAH3XW
title: 'Wave 08 Cycle 02 Design: CI And The New Test Regime'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 02 Design: CI And The New Test Regime

Ticket: vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`). Cycle document: [Cycle 02](../Cycles/wave-08-cycle-02-ci-and-regime.md). Plan: [Cycle 02 implementation plan](2026-12-17-wave-08-cycle-02-ci-and-regime-implementation.md).

Status: **approved**, 2026-12-17 (decision 15): revision 3 (Cycle document `2f6727e7`, design `94e1d5de`, plan `bf001680`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. No named edit to an existing test. Execution: inline, by a session (decision 15). Implementation: authorized, 2026-12-17, to start once Cycle 01 has merged (decision 16). Nothing has been run yet.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-9 is built: three workflow files, one script, and text. It changes no Rust code and no test. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `2f36d5cc` (2026-12-17). Cycle 01's `e2e` target is described from its approved design; it is not on main yet.
- "The CI tier" is K-1's steps; "the local CI tier" is the same commands through Devenv. "The regression suite" is every test target with `--all-features`.
- Ruling numbers R-n are this design's.

## Baseline Facts

F-1. **Build today** (`.github/workflows/build.yml`): `workflow_dispatch` only (`:3-5`); four-entry matrix, `fail-fast: false` (`:15-33`); Linux apt packages (`:37-56`, including `bubblewrap`, `passt`, `iproute2` for the real-sandbox tests); the AppArmor user-namespace sysctl (`:58-63`); macOS `brew install git openssl@3` with `OPENSSL_DIR` (`:65-71`); a PowerShell check of Git's helpers and Windows Perl and OpenSSL (`:73-97`), which the CI suite needs too (vendored OpenSSL on Windows; `OPENSSL_DIR` on macOS); `dtolnay/rust-toolchain@stable` with clippy (`:99-103`); `Swatinem/rust-cache@v2`, key the target, `cache-on-failure: true` (`:105-109`); a release build and its check (`:111-124`); one `cargo test` of `--lib`, 37 targets and `--bin manyhands-cli`, without `--all-features` (`:126-127`; it omits `read_characterization` and `editor_feasibility`); `sh scripts/check-cli-no-gpui.sh` (`:129-131`); the desktop release lint `cargo clippy --locked --target … --features desktop --bin manyhands -- -D warnings`, deliberately not `--all-features` (`:133-136`); `cargo test … --features desktop-test-support --bin manyhands` (`:138-139`). No timeouts, no `env`.

F-2. **Release's toolchain** (`.github/workflows/release.yml`): `actions/setup-python@v5` (`:92-94`), then `python -B scripts/release/workflow.py tools` (`:99-101`, id `tools`), which writes `rust=` and `cargo-about=` to `GITHUB_OUTPUT` from `packaging/tool-versions.env` (`scripts/release/workflow.py:20-36`, `:102-108`; the `tools` stage needs only `GITHUB_OUTPUT` and the standard library); `dtolnay/rust-toolchain@master` with `toolchain: ${{ steps.tools.outputs.rust }}` (`:130-134`), which makes it rustup's default; rust-cache key `release-<target>-<rust>` (`:136-140`); its checkouts set `persist-credentials: false`. `packaging/tool-versions.env` holds `RUST_VERSION=1.98.1`.

F-3. **Devenv's Rust**: `devenv.nix:50` sets only `languages.rust.enable = true`, so the toolchain is nixpkgs' (`channel` `nixpkgs`, which takes no `version`), from `devenv.lock`'s nixpkgs: `rustc 1.98.1 (48a229cea 2026-09-01) (built from a source tarball)` today; its `cargo --version` prints `1.98.0` though the package is 1.98.1. `flake.nix` pins its own nixpkgs and `packaging/nix/package.nix:42-43` asserts `rustc.version == RUST_VERSION`. PyYAML and `actionlint` are not in the Devenv shell; `nix run nixpkgs#actionlint` runs `actionlint`.

F-4. **The repository on GitHub**: public; default branch `main`, unprotected; Actions enabled for all actions, default token permissions read; registered workflows `build.yml` and `release.yml` only; release caches use 3.25 GB in four entries (2026-12-17).

F-5. **The factory's CI rule**: `factory setup` has the owner confirm that the remote runs "no CI with the repository's secrets or a write token on `manyhands/ticket/*` branches" (`src/factory/setup.rs:785`); the dispatcher publishes ticket branches after `review_ready`.

F-6. **The CLI's no-GPUI check** (`scripts/check-cli-no-gpui.sh`) runs `cargo tree` only: no build. Release runs it with `bash` on Windows.

F-7. **Features**: `desktop`, `desktop-test-support` (`desktop` plus GPUI Kit's test support) and `editor-probe` (`desktop`) (`Cargo.toml:9-13`); `--all-features` builds the `editor_feasibility` target (`:107-110`) and the desktop binary. `cargo test --test <target>` builds every binary target whose features are enabled, so `--all-features --test e2e` also links the desktop binary. 389 desktop tests are gated on `desktop-test-support` (for example `src/desktop/keys.rs:464`), against 171 under plain `cfg(test)`.

F-8. **Cycle 01's target** (its approved design): `tests/e2e.rs`, a libtest target, five journeys in parallel; it needs only `manyhands-cli` and `git`; it is in AGENTS.md's fast-tier list, or, under its decision 7's serial fallback, a `harness = false` SSH-harness target. Its review-ready comment on vh-4nrmr reports its record steps' answers and its measurements. Its L-5: the SSH fixture's Git helpers inherit the test process's environment.

F-9. **The area research** (2026-12-17, read-only): the integration targets and their areas, from each target's imports and header (Part E). Six SSH targets compile the library's source themselves (`#[path = "../src/lib.rs"] mod production`). `tests/support/mod.rs` is mounted by most fast targets, `cli_remote` and `remote_observation`; `ssh_harness.rs`, `ssh_privacy.rs` and `ssh_remote.rs` by every SSH target and by `e2e`. Many root modules of `src/repository/` keep their tests in sibling modules named `<module>_tests` (`src/repository.rs:54-74`), so their filter has no trailing `::`.

F-10. **The old regime's text**, which K-6 replaces: AGENTS.md `:28-30`, `:37-44`, `:45-91`, `:95-153`, `:155-180`, `:246-262`; `.github/CONTRIBUTING.md:23-30`; `README.md:17-22`; `packaging/README.md:344` ("The native Build workflow includes a Windows release build"); `.agents/skills/implementing-a-cycle/SKILL.md:3, 9, 71-78`; its `references/verification-and-delivery.md:9-23, 44-46, 56, 58-86`; `.agents/skills/planning-a-cycle/SKILL.md:106-111, 132`; its `references/approval-and-handoff.md:62, 71-72` and `references/reviewer-briefs.md:48, 57, 85`; `.agents/skills/review-cycle-docs/SKILL.md:30` and `references/review-matrix.md:13, 15`; `.agents/skills/working-on-a-ticket/SKILL.md:126-137, 276-297, 342` and `references/formats.md:50, 79, 107-110`. The published skills hold no regime text but `skills/manyhands-factory/SKILL.md:249`, which stays true. The skills drift test, `skills::tests::installed_skills_of_this_repository_match_the_published_set` (`src/skills_tests.rs:202`), compares only the published skills.

F-11. **Dispatch needs the default branch.** GitHub's documentation of `workflow_dispatch`: "This event will only trigger a workflow run if the workflow file exists on the default branch." Dispatching a registered workflow (`build.yml`) with `--ref <branch>` runs the branch's file, with its inputs.

F-12. **Markdown that builds read**: `include_str!` takes `docs/RFC/` and `docs/research/` files (`tests/cli/inventory.rs:25-27`, `tests/cli/exits.rs:633`, `tests/cli/recovery_tables.rs`, `tests/cli/authoring_exits.rs`, `tests/cli/collaboration_exits.rs`, `src/factory/workflow_tests.rs:23`, `src/factory/agent_tests.rs:687`) and `tests/fixtures/**` (`tests/editor_feasibility.rs:12-105`, the CLI input fixtures). Nothing reads `.manyhands/`, `docs/Cycles/`, `docs/Waves/`, `docs/plans/`, `docs/PRD/` or root Markdown into a build.

F-13. **Windows lint warnings**: Release run 49791003210's Windows job logs "`manyhands` (lib) generated 10 warnings", all `dead_code` in `src/repository/transport/agent.rs` (`:15`, `:17`, `:23-26`, `:37`, `:189`, `:194`, `:199`), each printed twice (the CLI and desktop builds); Linux and macOS log none. Build's Windows lint, with `-D warnings`, will fail on them (decision 14).

F-14. **The cache.** `Swatinem/rust-cache@v2` caches dependencies, never the workspace's own crates; `cache-on-failure` defaults to false. The crate is about 790,000 lines under `src/` and 220,000 under `tests/`.

## Part A: The CI Workflow (K-1)

`.github/workflows/ci.yml`:

```yaml
name: CI

on:
  push:
    branches-ignore: ['manyhands/document/**']
    tags-ignore: ['**']
    paths-ignore: &ignored
      - '.manyhands/**'
      - 'docs/Cycles/**'
      - 'docs/Waves/**'
      - 'docs/plans/**'
      - 'docs/PRD/**'
      - '*.md'
  pull_request:
    paths-ignore: *ignored

permissions:
  contents: read

concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}

jobs:
  lint:
    name: Lint (Linux x86_64)
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v4
        with:
          persist-credentials: false
      - name: Install Linux build dependencies
        run: |
          sudo apt-get update
          sudo apt-get install --yes --no-install-recommends git openssl \
            libasound2-dev libfontconfig-dev libglib2.0-dev libgtk-3-dev \
            libssl-dev libvulkan-dev libwayland-dev libx11-xcb-dev \
            libxkbcommon-x11-dev pkg-config
      - name: Read the pinned tools
        id: tools
        run: python3 -B scripts/release/workflow.py tools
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
          key: ci-lint-${{ steps.tools.outputs.rust }}
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - name: Format
        run: cargo fmt --check
      - name: Check the CLI has no GPUI dependency
        run: sh scripts/check-cli-no-gpui.sh
      - name: Lint
        run: cargo clippy --all-targets --all-features --locked -- -D warnings
  e2e:
    name: End-to-end journeys (Linux x86_64)
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    steps:
      # checkout (persist-credentials: false); apt with git, openssl, libssl-dev
      # and pkg-config only (e2e builds no GPUI); the pinned tools, Rust (no
      # components) and the toolchain check as above; rust-cache with
      # key: ci-e2e-<rust>, save-if main.
      - name: End-to-end journeys
        run: cargo test --locked --test e2e
```

YAML anchors are accepted in workflow files; if `actionlint` refuses them, the list is written twice. The `e2e` job's apt list is the plan's to confirm on the first run (R-3).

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
      # checkout (persist-credentials: false); Build's full Linux apt list (with
      # bubblewrap, passt, iproute2); Build's AppArmor user-namespace step; the
      # pinned tools, Rust (clippy) and the toolchain check as in ci.yml;
      # rust-cache with key: regression-<rust>, save-if main, cache-on-failure: true.
      - name: Every test target
        run: cargo test --all-features --locked --no-fail-fast
      - name: Lint the desktop release build
        if: ${{ !cancelled() }}
        run: cargo clippy --locked --features desktop --bin manyhands -- -D warnings
```

It is dispatched only once it is on main (F-11). GitHub notifies the owner of a failed scheduled run; AGENTS.md says who files it (Part F).

## Part C: The Build Workflow (K-3)

`.github/workflows/build.yml` keeps its name, its platform steps (F-1: apt and sysctl on Linux, brew on macOS, the PowerShell checks) and its four matrix entries, and changes:

- **Inputs.** `workflow_dispatch.inputs.suite` (`type: choice`, `ci` or `regression`, default `ci`) and `platforms` (`type: choice`, `all`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin`, default `all`).
- **The matrix from the input.** A first job, `matrix`, on `ubuntu-24.04`, writes to its output `include` a JSON array of the chosen entries (each `{runner, target, os}`), with `python3`; the build job reads it with `strategy: {fail-fast: false, matrix: {include: ${{ fromJSON(needs.matrix.outputs.include) }}}}`.
- **Timeouts.** `timeout-minutes: ${{ inputs.suite == 'regression' && 345 || 120 }}`.
- **Checkout** with `persist-credentials: false` (decision 9).
- **Python and the toolchain.** `actions/setup-python@v5` (as Release), the pinned tools, `dtolnay/rust-toolchain@master` with `toolchain`, `targets: ${{ matrix.target }}` and `components: clippy, rustfmt`, and the toolchain check with `shell: bash`.
- **No cache.** Build has no cache step: a dispatch-only workflow would only restore caches it saved itself, and saving them would crowd the repository's 10 GB (R-5). Every Build run is cold.
- **No release build** and no release-binary check (R-8).
- **The sandbox.** `env: MANYHANDS_REQUIRE_SANDBOX: ${{ inputs.suite == 'regression' && matrix.os == 'linux' && '1' || '0' }}`.
- **CI suite.** Each step `if: ${{ !cancelled() && inputs.suite == 'ci' }}`, so one failing step does not hide the next (F-13): `cargo fmt --check` (also `matrix.target == 'x86_64-unknown-linux-gnu'`); `bash scripts/check-cli-no-gpui.sh`; `cargo clippy --all-targets --all-features --locked --target <t> -- -D warnings`; `cargo test --locked --target <t> --test e2e`; the desktop release lint.
- **Regression suite.** Each step `if: ${{ !cancelled() && inputs.suite == 'regression' }}`: `cargo test --all-features --locked --no-fail-fast --target <t>`; the desktop release lint.
- The old "Test headless credential and platform contracts" and "Test the desktop" steps go: the regression suite runs every target with `--all-features`, which includes `desktop-test-support` and the desktop binary's tests.

## Part D: The Toolchain Check (K-4)

`scripts/check-toolchain.sh`:

```sh
#!/bin/sh
# Fails when the Rust on PATH is not the one packaging/tool-versions.env pins,
# which the CI, Regression and Build workflows install and Devenv's lock must
# match. To move Rust, change the pin, devenv.lock and flake.lock together.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
pinned=$(sed -n 's/^RUST_VERSION=//p' "$root/packaging/tool-versions.env" | tr -d '\r')
actual=$(rustc --version | cut -d ' ' -f 2 | tr -d '\r')
if [ "$actual" != "$pinned" ]; then
  echo "rustc $actual is not the pinned $pinned (packaging/tool-versions.env)." >&2
  exit 1
fi
```

It compares `rustc` only: Devenv's `cargo --version` prints `1.98.0` for the 1.98.1 package (F-3). `tr -d '\r'` covers a Windows checkout with CRLF. The comment in `packaging/tool-versions.env` gains: "Devenv's Rust must match; `scripts/check-toolchain.sh` checks it."

## Part E: The Area Table (K-7)

AGENTS.md's table holds each area's own tests (decision 6). Unit filters are substrings of test paths: a filter for a module with sibling `<module>_tests` has no trailing `::` (F-9). All commands run through Devenv with `--all-features --locked`, except `e2e`, which the local CI tier runs once without `--all-features` and which satisfies every row that names it. The `<module>` and `<area>` templates are exempt from the `--list` check. The plan's Task 5a checks every filter with `--list`: it corrects one that selects nothing, and tightens one that a substring makes select far beyond its area (for example `results` to `results_tests::` and `results::`); it does not widen the table.

| Changed path | Unit tests | The area's own integration targets |
| --- | --- | --- |
| `src/runtime.rs`, `src/lib.rs` | `--lib runtime` | `e2e` |
| `src/canonical.rs`, `src/canonical/` | `--lib canonical` | `canonical_foundation` |
| `src/results.rs` | `--lib results` | `mutation_contract`, `read_contract` |
| `src/forge.rs` | `--lib forge` | none |
| `src/skills.rs`, `skills/`, `.agents/skills/` | `--lib skills::` | `--test cli skills::` |
| `.manyhands/factory/` | `--lib factory::project_tests` | none |
| `src/drafts/` | `--lib drafts` | `drafts` |
| `src/factory/` | `--lib factory` | `--test cli factory::` |
| `src/repository.rs` | `--lib repository::tests` | `local_authoring`, `mutation_relationships` |
| other files directly under `src/repository/` | `--lib repository::<module>` for each touched module | `discovery_rebuild` for `discovery.rs`; `recovery_foundation_gate`, `journal_rejection` for `recovery.rs`; `local_authoring` for the item-writing modules |
| `src/repository/native_resolution/` | `--lib repository::native_resolution` | none |
| `src/repository/mutation/` | `--lib repository::mutation` | `mutation_contract`, `mutation_replay`, `mutation_confirmation`; a bind file also takes its verb's row: `bind/lifecycle*.rs` closure and promotion, `bind/comment.rs` comment publication, `bind/retire.rs` and `bind/poll_retirement.rs` context retirement, `bind/setup_cancel.rs` setup, the bridge verbs' files the bridges row |
| `src/repository/read/` | `--lib repository::read` | `read_boundary`, `read_comments`, `read_contract`, `read_credentials`, `read_items`, `read_relationships`, `read_repository`, `read_status`, `mutation_relationships` (relationship reads); `read_characterization` is `#[ignore]`d and not run |
| `src/repository/keys/` | `--lib repository::keys` | `key_material`, `key_storage`, `session_credentials`, `shared_key_registry`, `read_credentials`, `ssh_transport` |
| `src/repository/transport/` | `--lib repository::transport` | `ssh_transport`, `ssh_fixture`, `remote_observation`, `e2e` |
| `src/repository/remote/` | `--lib repository::remote::` | `remote_reservation`, `remote_observation`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery`; `mutation_remote` and `cli_remote` by Part E's case filters |
| `src/repository/local_sync/`, `src/repository/integration/` | `--lib repository::local_sync`, `--lib repository::integration` | `remote_synchronization`, `remote_merge_recovery`; `mutation_remote` by its case filter |
| `src/repository/closure/` | `--lib repository::closure` | `ticket_closure`, `--test cli lifecycle::`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/promotion/` | `--lib repository::promotion` | `document_promotion`, `--test cli lifecycle::`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/comment_publication*` | `--lib repository::comment_publication`, `--lib repository::remote_closure_comment` | `comment_publication`, `read_comments`; `mutation_remote` by its case filter |
| `src/repository/context_retirement/` | `--lib repository::context_retirement` | `--test mutation_confirmation retirement::`, `--test cli retirement::`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/setup/` | `--lib repository::setup` | `repository_enablement` |
| `src/repository/bridges/` | `--lib repository::bridges` | `mutation_bridges` |
| `src/bin/manyhands-cli.rs`, `src/bin/manyhands-cli/` | `--bin manyhands-cli` | `cli`, `e2e`; for a remote verb, that verb's `cli_remote` cases by its filter |
| `src/desktop/`, `src/main.rs` | `--features desktop-test-support --bin manyhands desktop::<area>` | none; and the desktop release lint, `cargo clippy --locked --features desktop --bin manyhands -- -D warnings` |
| `src/startup_reporting.rs` | `--features desktop-test-support --bin manyhands startup_reporting::tests` | none; and the desktop release lint |
| `Cargo.toml`, `Cargo.lock` | none | the local CI tier; a dependency change also runs `cargo test --all-features --locked --no-run` |
| `schemas/`, `tests/fixtures/*_v1/` | none | `cli`, `mutation_contract`, `read_contract` |
| `docs/RFC/`, `docs/research/` (compiled in, F-12) | `--lib factory::workflow_tests`, `--lib factory::agent_tests` | `--test cli inventory::`, `--test cli exits::`, `--test cli recovery_tables::`, `--test cli authoring_exits::`, `--test cli collaboration_exits::` |
| `tests/editor_feasibility.rs`, `examples/`, `assets/`, `tests/fixtures/editor_feasibility/` | none | `editor_feasibility` (needs `editor-probe`, in `--all-features`) |
| `scripts/release/` | `python3 -B -m unittest discover -s scripts/release/tests` | none |
| `tests/support/ssh_*` | none | `e2e` and every SSH-harness target, whole (they are that file's own) |
| other files under `tests/support/` | none | the targets that use the changed file (`grep` its module name) |
| a target's own files under `tests/` | none | that target's changed modules, by filter; for `mutation_remote` and `cli_remote`, a module file runs its case prefix and the top-level file (`tests/mutation_remote.rs`, `tests/cli_remote.rs`) runs the target whole |
| `.github/`, other `scripts/`, `packaging/`, `flake.*`, `devenv.*` | none | the CI run on push; the toolchain check for Devenv, flake and pin changes |

**The case filters of the two big SSH targets** (`mutation_remote`, 811 cases, about 52 minutes whole; `cli_remote`, about 13 minutes whole). Neither is run whole at review-ready unless its own files changed; an area's change runs the filters below, each verified by Task 5a with the runner's `--list` (R-11).

The SSH runner takes one filter per run (`tests/support/ssh_harness.rs:100-109`), a substring of the case name; an area with several filters runs each in turn. Counts are of 2026-12-17 (the case names rebuilt from each target's `CASES` and its macros: `both_verbs!`, `both!`, `cases!`).

| Area | `mutation_remote` filters (cases) | `cli_remote` filters (cases) |
| --- | --- | --- |
| `src/repository/closure/` | `_close` (178; 9 neighbours such as `_closed` match too), `c5_made_ready_` (27), `d5_progress_a_closure` (1) | `_close` (40) |
| `src/repository/promotion/` | `_promote` (143) | `_promote` (20) |
| `src/repository/comment_publication*` | `c4_comment_` (35) | `c4_collaboration_` (8) |
| `src/repository/remote/` | `c5_poll_` (90), `c4_merging_` (26), `c4_republish_` (26), `c4_resume_` (17), `c5_lifecycle_tracking_` (12) | `c5_polling_` (23) |
| `src/repository/local_sync/`, `integration/` | `local_sync` (10), `c4_merging_` (26) | `_sync_local` (4), `_resolve_local` (4) |
| conflicts and their resolution (`src/repository/remote/`, `local_sync/`) | `c4_conflict_read_` (23), `c4_resolution_` (41) | `c4_conflicts_` (10) |
| `src/repository/context_retirement/` | `retirement_` (105) | `retirement_` (1) |
| `src/repository/keys/`, `transport/` (host trust, unlock) | `pin` (15; 3 `retirement_f2_` neighbours, which Task 5a may tighten), `approv` (14), `unlock` (11), `replac`, `host_` | `observ` (12), `approv` (7), `replac` (4), `unlock` (10) |
| `src/repository/setup/` | `a_setup_branch` (1), `pull_only` (1) | `onboard` (3) |
| `src/repository/mutation/` (item and repo sync, cancellation) | `a_resume_` (18), `c5_cancel_` (99) | `interruption` (46) |
| CLI remote verbs (`src/bin/manyhands-cli/`) | none | the verb's area row above, and `c4_exits_` (3) |

With these filters, about 50 of `mutation_remote`'s 811 cases match none: top-level cases of `tests/mutation_remote.rs` (item and repo sync, push reconciliation, fencing) with no shared prefix, and a few singletons (`c5_lifecycle_remote_select_then_sync_finds_no_key`, `a_host_the_publication_remote_does_not_name_is_invalid_input`). They run in the nightly run, and whole at review-ready when `tests/mutation_remote.rs` itself changes.

## Part F: The Regime Text (K-6)

AGENTS.md says, in its own words and wrapping, the following; this is the normative content.

**Development.** Run Cargo through Devenv; GitHub Actions runners run Cargo directly. The static gates, each through Devenv: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `sh scripts/check-toolchain.sh` and `sh scripts/check-cli-no-gpui.sh`. The real-sandbox note stays, reworded: "The real-sandbox tests (`sandbox_or_skip`) need Devenv's bubblewrap, passt and iproute2 …" instead of "The fast tier's sandbox tests". Then:

1. **The local CI tier**, at review-ready: the static gates and `cargo test --locked --test e2e` (no `--all-features`, as CI).
2. **The area's own tests**, at review-ready: Part E's table. When unsure whether a change reaches an area, include it.
3. **CI**: a session-run ticket is review-ready only when the latest CI run that covers its last change CI does not ignore is green; a factory ticket's CI run comes after `review_ready`, and the person who sets `merge_approved` checks it first (decision 8). A red run that looks flaky is rerun once (`gh run rerun <id> --failed`); if main's latest run is red too, the owner decides; a ticket whose changes CI ignores entirely needs no run.
4. **The regression suite**: `cargo test --all-features --locked --no-fail-fast`, every target. It runs nightly on main and, before a release, through Build; nobody runs it for a ticket.

The old local test gate, fast-tier list, SSH-tier table, desktop and narrowing notes, and "stopgap" sentence go (vh-fdp7z's timing line with them, K-9). A ticket whose acceptance names the old fast tier or SSH tier runs this regime instead and says so in its review-ready comment. A new integration target is added to Part E's table under its area. To move Rust: `packaging/tool-versions.env`, `devenv.lock` and `flake.lock` together, then the toolchain check.

**Testing Strategy.** "When to run what" keeps between-step runs by exact name, "never a whole SSH target between steps", "don't rerun green tests on an unchanged tree", the 15-minute stop and recording runs in the ticket; "the fast and SSH tiers run once at review-ready" becomes "the local CI tier and the area's own tests run once at review-ready". "Where a new test goes" is unchanged, and gains: a new end-to-end journey goes in `e2e` only for a flow a person uses that no journey covers. It notes Cycle 01's L-5: the SSH fixture's Git helpers inherit the test process's environment, so a failure only one machine shows points there first.

**Native CI** becomes **CI**: the CI workflow runs on every push and pull request except those that touch only `.manyhands/`, the planning folders or root Markdown, document branches and tags; the regression workflow runs nightly; a red night is filed as a follow-on ticket by the owner, or by a session with the owner's go-ahead, not held against the Cycle that merged last; Build runs only when dispatched, `gh workflow run build.yml --ref <branch> --field suite=ci|regression --field platforms=all|<target>`; each dispatch of Build or Regression needs the owner's approval; before a release the owner dispatches Build twice on all platforms, with the CI suite and with the regression suite, and the results are information (decision 4; Wave decisions 5 and 6); when one platform fails, dispatch Build with that platform, fix, run the affected tests locally, dispatch it again, then once with `all`; there are no matrix-narrowing commits.

**Factory workers.** The implementer, at `review_ready`, runs the local CI tier and the area's own tests, by Part E's table and filters; the reviewer as today; the person who sets `merge_approved` checks the branch's CI run (decision 8); the closer runs the static gates and `git merge-tree`, and the area's tests again only if main brought code since the review; "the full suite and native CI run after merge" becomes "the regression suite runs nightly". "Never dispatch native CI or push" becomes "never dispatch a workflow or push".

**CONTRIBUTING and the README** give the static gates and `cargo test --locked --test e2e`, and point to AGENTS.md for the area table, instead of a bare `cargo test --all-features --locked`. `packaging/README.md:344` says Build no longer builds release binaries; Release does.

**The project-only skills** (F-10's lines): each says "the local CI tier and the area's own tests at review-ready", not the fast tier and SSH table; "review-ready when the gates pass and the latest CI run covering the last change is green" (decision 8), not "on its local Devenv gates; native CI after merge"; "add a new test target to AGENTS.md's area table", not "to the CI workflow's test list"; the native-CI-after-merge procedure in `verification-and-delivery.md` becomes the CI section's dispatch procedure; `working-on-a-ticket`'s "SSH targets alone take about 1 h 36 min" goes, and its desktop line keeps the desktop release lint (Part E's desktop row). `working-on-a-ticket`'s factory mode says the implementer cannot see its own CI run (decision 8).

## Part G: Cycle 01's Obligations (K-8)

- Build's CI suite runs `--test e2e` (Part C).
- Part E selects `e2e` for `tests/support/ssh_*`, the transport, `runtime` and the CLI.
- If Cycle 01 took its serial fallback, `e2e` is an SSH-harness target: Part E's rows still name it, and the CI command is unchanged.
- For each record step whose answer differs from a published skill (Cycle 01's review-ready comment), the skill that states it is corrected under `skills/`, the installed copies refreshed with `skills install --target agents --scope project --confirm`, and the drift test run.
- Cycle 01's L-5 in AGENTS.md's Testing Strategy (Part F).

## Testing

No Rust code changes, so the static gates and the local CI tier are the Rust evidence. The workflows are checked with `nix run nixpkgs#actionlint -- .github/workflows/*.yml` before each push that changes them, and tested by running them: CI on a push of the branch, Build by dispatch with the owner's approval. The skills area's own tests run because the skills change (Part E). Part E's filters are checked with `--list`.

## Named Edits To Pre-Existing Tests

None.

## Document Amendments

- AGENTS.md, CONTRIBUTING, the README, `packaging/README.md` and the project-only skills: Part F.
- `packaging/tool-versions.env`'s comment: Part D.
- Published skills: only Part G's corrections, if any.
- Wave 08 document: Cycle 02's boxes ticked after the close.

## Rulings

R-1. **The CI gate** (decision 8). "The latest CI run that covers the last change CI does not ignore" is the latest run whose commit has the same tree as the branch's head outside the ignored paths; a run cancelled by a newer push does not count. Cost if wrong: a stale green run accepted; the closer's `merge-tree` and the nightly still check.

R-2. **`e2e` without `--all-features` in CI** (departure 2). It needs only `manyhands-cli` (F-8); clippy still compiles everything with `--all-features` in check mode.

R-3. **The CI jobs install no sandbox packages and set no sysctl**: no CI-tier step starts a sandbox. The `e2e` job's smaller apt list is confirmed on the first run; a missing package is added there.

R-4. **`paths-ignore`, `branches-ignore`, `tags-ignore`** (departure 3). Only paths no build reads are ignored (F-12); document branches carry only documents and main's merges, which main's own run checks.

R-5. **Caches are saved only from main, by CI and Regression**; Build has no cache step. Keys are per workflow, job and Rust version. Cost if wrong: a cold first run on a branch whose dependencies changed.

R-6. **Concurrency.** CI cancels an older run of the same ref except on main, so a merge's run and its cache save finish; Regression does not cancel.

R-7. **Read-only, no secrets, no persisted credentials** (decision 9). Every workflow this Cycle writes, Build included, has `permissions: contents: read`, uses no secret, and checks out with `persist-credentials: false`, which keeps the factory's CI rule (F-5). Release keeps its secrets, dispatch-only on main.

R-8. **No release build in Build.** Release builds the binaries; Build tests.

R-9. **The nightly requires the sandbox** (`MANYHANDS_REQUIRE_SANDBOX=1`, as Devenv does); so does Build's Linux regression suite. If a run shows the runner cannot start one, the setting changes only with the owner's approval and a follow-on ticket, since it drops the real-sandbox coverage.

R-10. **Build time** (decision 12): two parallel CI jobs from the start; CI-only `env` (for example `CARGO_PROFILE_DEV_DEBUG: line-tables-only`) only if the warm run is over ten minutes; paid or developer-facing changes go to the owner.

R-11. **The big SSH targets by filter** (K-7). `mutation_remote` and `cli_remote` run at review-ready only through Part E's case filters, never whole, unless their own files changed.

R-12. **Dispatching needs approval.** A push runs CI with no approval; dispatching Build or Regression by hand needs the owner's approval each time.

R-13. **The cron**, 05:17 UTC daily: off the hour, since GitHub delays scheduled runs most at the top of the hour. The owner can move it.

R-14. **Failures and their owners** (decisions 13 and 14, Wave decision 6): this Cycle's workflow or script, fixed here; `e2e` failing on Linux in the CI tier, a stop for the owner; `e2e` failing elsewhere, the old suite failing, or Windows' lint warnings, follow-on tickets proposed to the owner.

## Unverified

- U-1. The CI jobs' times, cold and warm (K-1, K-5): cold in Task 2, warm after merge.
- U-2. That Build's apt list is enough for `clippy --all-features` on Linux (it has been enough for `cargo build --features desktop,editor-probe`).
- U-3. That the desktop binary's tests run headless on the Linux runner under `--all-features` (Build's "Test the desktop" step never ran: F-1).
- U-4. That the runner starts the real sandbox with Build's packages and sysctl (R-9).
- U-5. That the Linux regression finishes inside 345 minutes, and whether Windows' does (decision 11).
- U-6. That YAML anchors pass `actionlint` and GitHub (Part A).

Each is settled by the first runs; R-14 says whose a failure is.

## Alternatives Rejected

- **A `rust-toolchain.toml`** with a rust-overlay input: decision 3.
- **The CI tier on four platforms on every push**: Wave decision 5.
- **Keeping matrix-narrowing commits**: the `platforms` input does the same with no commit.
- **A separate workflow for the pre-release runs**: Build's two suites are those runs.
- **`cargo check` in CI**: departure 1.
- **Landing `regression.yml` on main ahead of the Cycle** so it can be dispatched from the branch: Build's regression suite runs the same commands before merge (departure 5).

## Risks

- **The first runs are red** with old failures (the Windows and macOS lib failures of 2026-11-23, the known load flakes, Windows' lint warnings). Expected; they become tickets.
- **The ten-minute target is out of reach** even warm (F-14, L-7). Decision 12's free remedies, then the owner.
- **A Cycle's own area misses a break** in another area's target (L-2). The nightly run is the backstop.
