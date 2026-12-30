# Manyhands

## Structure

- This is one root Cargo package, not a workspace. It declares two binaries:
  `manyhands` is the desktop entry point in `src/main.rs` and requires the
  `desktop` feature; `manyhands-cli` is the headless entry point in
  `src/bin/manyhands-cli.rs`.
- Put domain logic shared by both front ends in `src/lib.rs`. It must not
  depend on GPUI or GPUI Kit; those dependencies belong only to the desktop
  binary and desktop-only modules.
- Published skills: `skills/` is the canonical set that releases ship;
  `.agents/skills/` (which `.claude/skills` links to) holds the installed copy
  that agents in this repository read, plus the project-only skills
  (`implementing-a-cycle`, `planning-a-cycle`, `review-cycle-docs`,
  `working-on-a-ticket`), which exist only there. Never edit a published
  skill's installed copy. Edit it under `skills/`, then refresh the installed
  copies and commit both:
  `devenv shell -- cargo run --locked --bin manyhands-cli -- skills install --target agents --scope project --confirm`
  (without `--confirm` it only shows what differs). A library unit test
  (`skills::tests::installed_skills_of_this_repository_match_the_published_set`)
  fails when they drift.
- Desktop code depends directly on `gpui-kit` only. It supplies the compatible GPUI API through `gpui_kit::*`; a separate direct `gpui` dependency is forbidden.
- Initialize GPUI Kit with `gpui_kit::init(cx)` inside `app.run` before using components, and make `Root` the first view created for each window.

## Development

- Run local and agent Rust commands through Devenv: `devenv shell -- cargo <command>`.
  GitHub Actions runners run Cargo directly.
- In the Devenv shell, `manyhands-cli` is the pinned build of this
  repository's flake (`devenv.yaml`'s `manyhands` input) that this project's
  factory account runs. Do not run it on this machine's own registry, which
  an older build may not read: use a build of current main there,
  `target/debug/manyhands-cli`, or
  `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.
- The static gates, across the whole tree:
  ```sh
  devenv shell -- cargo check --all-features --locked
  devenv shell -- cargo fmt --check
  devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
  devenv shell -- sh scripts/check-toolchain.sh
  devenv shell -- sh scripts/check-cli-no-gpui.sh
  ```
  The real-sandbox tests (`sandbox_or_skip`) need Devenv's bubblewrap, passt and iproute2 and unprivileged user namespaces; under Devenv they fail rather than skip when the sandbox cannot start.
  They cannot start inside another bubblewrap sandbox, such as a factory worker's, even with `/dev/net/tun` (Wave 07 Cycle 08's decision 17): there run them with `MANYHANDS_REQUIRE_SANDBOX=0`, and they skip.
- The test regime (owner decisions, 2026-12-17, Wave 08). Once, at
  review-ready:
  1. **The local CI tier:** the static gates and
     `devenv shell -- cargo test --locked --test e2e` (without
     `--all-features`, as CI runs it).
  2. **The area's own tests:** for each changed path, the tests that "The
     area's own tests" below names. When unsure whether a change reaches an
     area, include it. A break in another area's target is left to the
     nightly regression run, except a test that names an answer the change
     alters ("A changed answer", below).
  3. **A green CI run.** A ticket a session works is review-ready only when
     the latest CI run that covers its last change CI does not ignore is
     green. A factory ticket's run comes after `review_ready`, when the
     dispatcher publishes its branch, and the person who sets
     `merge_approved` checks it first. A red run that looks flaky is rerun
     once (`gh run rerun <id> --failed`); if main's latest run is red too,
     the owner decides. A ticket whose changes CI ignores entirely needs no
     run.

  The regression suite runs every target under nextest, then the doctests,
  which nextest does not run:
  ```sh
  devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast
  devenv shell -- cargo test --doc --all-features --locked
  ```
  It runs nightly on main and, before a release, through Build (see "CI").
  Nobody runs it for a ticket: between steps and at review-ready the commands
  stay `cargo test`. Its profile is `.config/nextest.toml`'s `regression`.
  - **The slowest tests:** each run writes
    `target/nextest/regression/junit.xml`, and the Regression and Build
    workflows upload it as the artifact `junit-<target>` (Build's split
    runs, on every platform, as `junit-<target>-<k>of<n>`, one per job).
    `python3 scripts/slowest-tests.py target/nextest/regression/junit.xml 40`
    prints its 40 slowest tests.
  - **Test times:** `python3 scripts/test-times.py report <junit.xml>...`
    prints each binary's totals against the baseline and the 40 slowest
    tests; the nightly writes the same to its summary page and warns over
    budget (information for the owner, never a failure).
  - **The baseline:** `.config/test-times.json` is regenerated from a
    nightly's JUnit file with `test-times.py baseline`, when the owner accepts
    added test time, in a commit that says why. `budget` and `slowest_speed`
    change only with the owner's OK.
  - **Flaky tests:** a test that fails under load and passes alone is listed
    in the profile's retry entry (up to two retries) with its ticket, with
    the owner's OK; it leaves the list when its ticket closes. A test is
    never retried without a ticket.
  - **Tests that need quiet:** a test with a wall-time bound, a PTY deadline
    or a closed-output deadline, or one that fails only beside others (with
    its ticket and the owner's OK), is listed in the profile's run-alone
    override of its binary, with the line it protects.
  - **Coverage:** `scripts/coverage/measure.py run --out target/coverage/<name>`
    runs the regression profile instrumented, filing each test's profile by
    group (a module, an SSH case name's first words, or a slow test alone),
    and `report` counts the line, region and function coverage of product
    code per group and per binary. It reads from `target/coverage/inputs/`
    (`--inputs`; the Cycle 05 design's Part C and its execution ledger's
    Task 0 say how they are made): the JUnit files of a reference run, as
    `reference/<artifact>/junit.xml`, from `gh run download` of a Build
    `suite=regression`, `platforms=all`, `whole=true` run within its
    artifacts' retention (a default run skips the smaller set's tests on
    Windows and macOS, so they would cost 0 and be missing from the JUnit);
    `reference/RUN`, that run's id on one line, which the filter's header
    names and `run.json` records; `inventory/`, Cycle 04's failure runs, for
    `cycle-04-causes.json` only; and `solo.txt`, the tests whose Windows plus
    macOS seconds in the reference run are at least 300, as `<binary> <name>`
    lines, sorted. `run` refuses uncommitted changes in `src/`, `tests/`,
    `Cargo.toml`, `Cargo.lock` and `.config/nextest.toml`. It is a whole suite
    run with a second full build (about 20 minutes, then 6 for the report, on
    this machine): stop the factory, build nothing else, and run each command
    in its own systemd user unit, never in the terminal, since memory pressure
    ends the whole terminal session:
    ```sh
    systemd-run --user --unit=<name>-run -p MemoryHigh=40G -p MemoryMax=48G --working-directory=<worktree> --setenv=PATH="$PATH" --setenv=HOME="$HOME" -- devenv shell -- python3 scripts/coverage/measure.py run --out target/coverage/<name>
    ```
    then the same with `--unit=<name>-report` and `report --out
    target/coverage/<name>`, and for `check` `--unit=<name>-check-aim` (one
    unit per command: a run with a failing test exits 100, which leaves its
    unit loaded as failed and its name taken). Read the result from
    `journalctl --user -u <unit>` ("Main process exited … status=N") or
    `run.json`'s `exit_status`: `systemctl --user show` of a unit that
    succeeded and was unloaded prints a default 0. For one area,
    `devenv shell -- cargo llvm-cov nextest --profile regression --all-features --locked -E '<filterset>' --html`
    reports its coverage, and also builds everything instrumented. Coverage is
    not part of review-ready.
  - **The smaller Windows and macOS set:** Windows and macOS run the
    regression profile's default filter, `.config/nextest.toml`'s last
    override. `measure.py select` and `check` make it from a finished `run`
    and `report` and the review of them by hand (`restored.json`); `check`
    runs in its own unit too (about 40 minutes and 11 GB per list). It
    changes only from a new measurement and with the owner's OK.
    `scripts/coverage/cycle-04-causes.json` and `under-measured.json` name
    today's tests: a rename makes `select` fail, and they are updated by
    hand. A test that runs only on Windows or macOS, or that tests
    platform-specific code, goes in a group the list keeps. A test in an
    excluded group's module or case-name prefix (the rule in
    `scripts/coverage/group.py`) is excluded there too; a test in a new
    module runs everywhere. Linux and a Build run with `whole=true` run every
    test there too, and a filtered Build run selects its tests from every
    test.

  A ticket whose acceptance still names the old fast tier or SSH tier runs
  this regime instead, and its review-ready comment says so.
- Add a new integration test target to the table in "The area's own tests",
  under its area.
- To move Rust, change `packaging/tool-versions.env`, `devenv.lock` and
  `flake.lock` together, then run `scripts/check-toolchain.sh`.
- Smoke-test the CLI skeleton with `devenv shell -- cargo run --locked --bin manyhands-cli`; it opens no window.
- Smoke-test the desktop app with `devenv shell -- cargo run --locked --features desktop --bin manyhands`; it requires an active desktop display.

### The area's own tests

Owner decision, 2026-12-17: the tests of a change are the unit tests of the
modules it touches and the integration targets this table names as that
area's own. Run each through Devenv as
`cargo test --all-features --locked <selection>`, except `e2e`: the local CI
tier runs it once, and that run serves every row that names it. A unit filter
is a substring of the test path; a module whose tests sit in a sibling
`<module>_tests` module takes no trailing `::`. `<module>` and `<area>` stand
for the module or area the change touches.

| Changed path | Unit tests | The area's own integration targets |
| --- | --- | --- |
| `src/runtime.rs`, `src/lib.rs` | `--lib runtime::` | `e2e` |
| `src/canonical.rs`, `src/canonical/` | `--lib canonical::` | `canonical_foundation` |
| `src/results.rs` | `--lib results` | `mutation_contract`, `read_contract` |
| `src/forge.rs` | `--lib forge::` | none |
| `src/skills.rs`, `skills/`, `.agents/skills/` | `--lib skills::` | `--test cli skills::` |
| `.manyhands/factory/` | `--lib factory::project_tests` | none |
| `src/drafts/` | `--lib drafts::` | `drafts` |
| `src/factory/` | `--lib factory` | `--test cli factory::` |
| `src/repository.rs` | `--lib repository::tests` | `local_authoring`, `mutation_relationships`, `repository_enablement` |
| other files directly under `src/repository/` | `--lib repository::<module>` for each touched module | `discovery_rebuild` for `discovery.rs`; `recovery_foundation_gate`, `journal_rejection` for `recovery.rs`; `local_authoring` for the item-writing modules |
| `src/repository/path_identity*` | `--lib repository::path_identity` | none |
| `src/repository/native_resolution/` | `--lib repository::native_resolution` | none |
| `src/repository/mutation/` | `--lib repository::mutation` | `mutation_contract`, `mutation_replay`, `mutation_confirmation`; a bind file also takes its verb's row: `bind/lifecycle*.rs` closure and promotion, `bind/comment.rs` comment publication, `bind/retire.rs` and `bind/poll_retirement.rs` context retirement, `bind/setup_cancel.rs` setup, the bridge verbs' files the bridges row; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/read/` | `--lib repository::read` | `read_boundary`, `read_comments`, `read_contract`, `read_credentials`, `read_items`, `read_relationships`, `read_repository`, `read_status`, `mutation_relationships` (relationship reads); `read_characterization` is `#[ignore]`d and not run |
| `src/repository/keys/` | `--lib repository::keys` | `key_material`, `key_storage`, `session_credentials`, `shared_key_registry`, `read_credentials`, `ssh_transport`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/transport/` | `--lib repository::transport` | `ssh_transport`, `ssh_fixture`, `remote_observation`, `e2e`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/remote/` | `--lib repository::remote::` | `remote_reservation`, `remote_observation`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/local_sync/`, `src/repository/integration/` | `--lib repository::local_sync`, `--lib repository::integration` | `remote_synchronization`, `remote_merge_recovery`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/closure/` | `--lib repository::closure` | `ticket_closure`, `--test cli lifecycle::`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/promotion/` | `--lib repository::promotion` | `document_promotion`, `--test cli lifecycle::`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/comment_publication*` | `--lib repository::comment_publication`, `--lib repository::remote_closure_comment` | `comment_publication`, `read_comments`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/context_retirement/` | `--lib repository::context_retirement` | `--test mutation_confirmation retirement::`, `--test cli retirement::`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/setup/` | `--lib repository::setup` | `repository_enablement`; `mutation_remote` and `cli_remote` by their case filters |
| `src/repository/bridges/` | `--lib repository::bridges` | `mutation_bridges` |
| `src/bin/manyhands-cli.rs`, `src/bin/manyhands-cli/` | `--bin manyhands-cli` | `cli`, `e2e`; for a remote verb, that verb's `cli_remote` cases by its area's filters |
| `src/desktop/`, `src/main.rs` | `--bin manyhands desktop::<area>` | none; and the desktop release lint, `cargo clippy --locked --features desktop --bin manyhands -- -D warnings` (not `--all-features`) |
| `src/startup_reporting.rs` | `--bin manyhands startup_reporting::tests` | none; and the desktop release lint |
| `Cargo.toml`, `Cargo.lock` | none | the local CI tier; a dependency change also runs `cargo test --all-features --locked --no-run` |
| `schemas/`, `tests/fixtures/*_v1/` | none | `cli`, `mutation_contract`, `read_contract` |
| `docs/RFC/`, `docs/research/` (compiled into tests) | `--lib factory::workflow_tests`, `--lib factory::agent_tests` | `--test cli inventory::`, `--test cli exits::` (it also selects `authoring_exits::` and `collaboration_exits::`), `--test cli recovery_tables::` |
| `tests/editor_feasibility.rs`, `examples/`, `assets/`, `tests/fixtures/editor_feasibility/` | none | `editor_feasibility` |
| `scripts/release/` | `python3 -B -m unittest discover -s scripts/release/tests` (not Cargo) | none |
| `.gitattributes` | none | `git ls-files --eol`'s `i/` column unchanged, and the release scripts' tests (`python3 -B -m unittest discover -s scripts/release/tests`) |
| `tests/support/ssh_*` | none | `e2e` and every SSH-harness target (the `harness = false` targets in `Cargo.toml`), whole: they are that file's own |
| other files under `tests/support/` | none | the targets that use the changed file (`grep` for its module name) |
| a target's own files under `tests/` | none | that target's changed modules, by filter; for `mutation_remote` and `cli_remote`, a module file runs its case prefix and the top-level file runs the target whole |
| `.github/`, other `scripts/`, `packaging/`, `flake.*`, `devenv.*` | none | the CI run on push; the toolchain check after a Devenv, flake or pin change |
| `scripts/test-times.py`, `.config/test-times.json`, `scripts/coverage/`, `scripts/tests/` | none | `python3 -B -m unittest discover -s scripts/tests` (not Cargo; these tests run locally only, not in CI) |
| `.config/nextest.toml` | none | `devenv shell -- cargo nextest list --profile regression --all-features --locked` and `devenv shell -- cargo nextest show-config test-groups --profile regression --all-features --locked`: both must succeed |

**A changed answer** (owner decision, 2026-12-27, after a nightly that four
tickets broke in targets their rows did not list): a change to a value that
tests assert, such as a result code, an error kind, a recovery action,
guidance text, a golden fixture or the registry's tables, also runs, by
exact name, each test that names the old value
(`git grep -n '<old value>' tests src`; for a new registry table, search for
a table listed beside it, such as `request_records`). The rows above do not
list them all. An SSH-harness case found this way runs by its exact name,
never its whole target.

**`mutation_remote` and `cli_remote`**, the two big SSH-harness targets
(about 52 and 13 minutes whole), run at review-ready only through the case
filters below, never whole, unless their top-level file
(`tests/mutation_remote.rs`, `tests/cli_remote.rs`) or a `tests/support/` file
they mount changed. A change to one of their module files runs that module's
case prefix. The SSH runner takes one filter per run, a substring of the case
name, so an area with several filters runs each in turn:
`devenv shell -- cargo test --all-features --locked --test mutation_remote <filter>`.

| Area | `mutation_remote` filters | `cli_remote` filters |
| --- | --- | --- |
| `src/repository/closure/` | `_close`, `c5_made_ready_`, `d5_progress_a_closure` | `_close` |
| `src/repository/promotion/` | `_promote` | `_promote` |
| `src/repository/comment_publication*` | `c4_comment_` | `c4_collaboration_` |
| `src/repository/remote/` | `c5_poll_`, `c4_merging_`, `c4_republish_`, `c4_resume_`, `c5_lifecycle_tracking_` | `c5_polling_` |
| `src/repository/local_sync/`, `src/repository/integration/` | `local_sync`, `c4_merging_` | `_sync_local`, `_resolve_local` |
| conflicts and their resolution (`src/repository/remote/`, `src/repository/local_sync/`) | `c4_conflict_read_`, `c4_resolution_` | `c4_conflicts_` |
| `src/repository/context_retirement/` | `retirement_` | `retirement_` |
| `src/repository/keys/`, `src/repository/transport/` (host trust, unlock) | `_pin`, `approv`, `unlock`, `host_` | `observ`, `approv`, `replac`, `unlock` |
| `src/repository/setup/` | `a_setup_branch`, `pull_only` | `onboard` |
| `src/repository/mutation/` (item and repository sync, cancellation) | `a_resume_`, `c5_cancel_` | `interruption` |
| CLI remote verbs (`src/bin/manyhands-cli/`) | none | the verb's area row above, and `c4_exits_` |

About 50 `mutation_remote` cases match none of these: the top-level cases of
`tests/mutation_remote.rs` (item and repository sync, push reconciliation,
fencing) and a few others. They run nightly, and whole when
`tests/mutation_remote.rs` changes.

## Testing Strategy

Owner decision, 2026-11-06. The SSH-harness targets run every case in its own
child process, one case after another, so each SSH case costs seconds and every
new one makes the suite slower. Test time is a budget. These rules override any
skill or plan that asks for broader runs.

### When to run what

- **Between steps:** run `cargo check` (or `clippy`) and only the tests you
  just wrote or changed, selected by exact name:
  `--lib <module>::<test>`, or `--test <target> <name> -- --exact`. An SSH
  target accepts the same name filter and `--exact`, so run a single case,
  never the whole target, to check a step.
- **Never run a whole SSH target between steps.** The local CI tier and the
  area's own tests in Development run **once, at review-ready**. Run them
  again only for an area whose code or tests changed after that run.
- **Don't rerun green tests on an unchanged tree** to "make sure". A rerun
  needs a changed tree, a failure, or a specific doubt you can name.
- **Stop at 15 minutes.** If any single test command between steps takes
  longer than about 15 minutes, stop, narrow the filter, and note the slow
  target in the ticket instead of waiting it out.
- Record in the ticket which tests ran at each checkpoint, so the next session
  doesn't repeat them.

### Where a new test goes

Use the cheapest layer that can catch the regression:

1. **Library unit test (default).** Test decision logic directly: what to
   prune, merge, retry, report or reject. Use a local `git2` repository on
   disk, a registry in a tempdir, and an injected clock (`*_at(now)`
   functions). `src/repository/remote/poll_tests.rs` shows the pattern. Put
   variations in one table-driven test, not in many separate cases.
2. **Non-SSH integration target.** For CLI and public-API contracts, use a
   local or `file://` remote, not SSH.
3. **SSH-harness case, by exception.** Use only for behavior that depends on
   the transport: authentication, host trust, wire-protocol framing, network
   interruption, and output privacy over SSH. A new feature gets at most one
   SSH case, an end-to-end check that the pieces connect. Its edge cases
   belong in unit tests. Write in the plan why the behavior needs SSH.

Also:

- **No real waits.** Don't `sleep` to let time pass, to age a lease, or to wait
  out a throttle. Inject the clock or the duration instead. Sleeps already in
  the suite are debt to remove when you touch the test.
- **Desktop: test behavior, not appearance.** Test model state, actions,
  enablement, navigation and what a service receives. Don't add tests for
  fonts, icons, styles, layout or that a view "renders". If an existing
  appearance test breaks because of a deliberate visual change, delete it.
- **Golden fixtures:** one per output format or contract, not one per
  scenario.
- **Prefer extending an existing integration target** (a module under
  `tests/<target>/`) to creating a new one. Each target is a separate binary
  that has to link.
- **Each new test must catch something existing tests don't.** Before adding
  one, check whether a test already pins the behavior, and extend that test
  instead.
- **A new end-to-end journey** goes in `e2e` only for a flow a person uses
  that no journey covers yet.
- **The SSH fixture inherits the test process's environment.** Its Git
  helpers see your `HOME` and Git configuration in a local run, so a failure
  that only one machine shows points there first.
- **Temporary directories:** a test that creates a repository, a world or a
  data directory in a temporary directory makes it under `canonical_temp_dir()`
  (from `tests/support/` for integration targets;
  `crate::repository::path_identity::test_support` for the library's tests). A
  test that checks what the library stored compares with `fs::canonicalize` of
  its root, because on Windows the library stores the verbatim form.
- **Paths libgit2 reports:** product code compares a path libgit2 reports with
  a stored or another reported path only through
  `src/repository/path_identity.rs`. The module's source scan test fails
  otherwise.
- **A platform lacks the subject:** gate the test with
  `#[cfg_attr(<platforms>, ignore = "<reason>")]`; for an SSH-harness case,
  leave it out of its target's case list on those platforms, with the reason
  beside it. Never write a test that checks its platform and passes. Each gate
  needs the owner's OK.
- **Two local reproductions** of the platform classes, on Linux:
  - Windows' `core.autocrlf=true` class:
    `devenv shell -- env XDG_CONFIG_HOME=<dir> cargo test …`, where
    `<dir>/git/config` holds `[core]` and `autocrlf = true`.
  - The alias class of macOS's `/private/var` and Windows' 8.3 short names:
    `devenv shell -- env TMPDIR=<link> cargo test …`, where `<link>` is a
    symlink to a real directory.

## CI

Owner decisions, 2026-12-17 (Wave 08).

- **The CI workflow** (`.github/workflows/ci.yml`) runs the CI tier on Linux
  x86_64 for every push and pull request: `cargo fmt --check`, the toolchain
  and no-GPUI checks, clippy (which stands in for `cargo check` there) and
  `cargo test --locked --test e2e`. It skips pushes and pull requests that
  touch only `.manyhands/`, `docs/Cycles/`, `docs/Waves/`, `docs/plans/`,
  `docs/PRD/` or root Markdown; pushes to document branches
  (`manyhands/document/**`) and tag pushes run none. It runs with a read-only
  token and no secrets.
- **The Regression workflow** (`.github/workflows/regression.yml`) runs the
  regression suite (see Development) nightly on main, with the real sandbox
  required, then lints the desktop release build. Its job timeout is 240
  minutes, about 1.25 times a run on the slowest runners measured. A "Test
  times" step writes each binary's time against the baseline to the run's
  summary page and warns over budget: information for the owner, never a
  failure. A red night becomes a follow-on ticket, filed by the owner or by a
  session with the owner's go-ahead; it is not held against the Cycle that
  merged last.
- **The Build workflow** (`.github/workflows/build.yml`) runs only when
  dispatched, on Linux x86_64 and aarch64, Windows x86_64 and macOS aarch64
  or on one of them:
  `gh workflow run build.yml --ref <branch> --field suite=ci|regression --field platforms=all|<target>`.
  `suite=ci` runs the CI tier and the desktop release lint; `suite=regression`
  runs the regression suite (every test target under nextest, then the
  doctests; the real sandbox required on Linux) and the desktop release lint.
  Every platform splits the regression suite across several jobs (nextest's
  `slice:` partitions; the matrix entry's `partitions`). Each job runs as many
  test threads as its runner has cores (the matrix entry's `test_threads`: 4
  on Linux and Windows, 3 on macOS); Wave 08 Cycle 06's measurements kept no
  higher count. Windows and macOS run the smaller set (see Development) by
  default; `--field whole=true` runs every test there. The test targets build
  in a step of their own, before the tests run. Windows' `suite=regression`
  jobs put `TMP` and `TEMP` on D:, through the 8.3 short spelling of a
  directory there, so that the tests meet a short-name alias as they do under
  `C:\Users\RUNNER~1`; 8.3 name generation is on for D: only while that
  directory is made and off again after, so the tests that make 100,001
  entries do not pay for it. `suite=ci` keeps the runner's own temporary
  directory. Every Build job builds with debug information as line tables
  (the matrix entry's `debug`): Build only, since local builds, the nightly
  and CI keep full debug information. To check a fix, add
  `--field filter='<filterset>'` to a `suite=regression` dispatch, for
  example `test(=repository::local_sync::record_tests::<name>)`: only the
  tests the nextest filterset selects run, selected from every test, in one
  job per platform, without the doctests and the desktop release lint.
  It builds no release binaries; Release does.
- Each dispatch of Build or Regression needs the owner's approval; approval
  for one run does not carry over to the next.
- Before a release the owner dispatches Build twice on all platforms, with
  `suite=ci` and with `suite=regression`. The results are information, not a
  gate. Each platform's regression timeout is its matrix entry's
  `regression_timeout`: twice the longest job measured on it in a set run
  and a whole run, rounded up to 5 minutes, never above 345; a filtered
  run's is 345.
- When one platform fails, dispatch Build for that platform only, fix the
  failure, run the affected tests locally through Devenv, dispatch it again,
  and then once more with `platforms=all`, so that a fix for one platform
  does not break another. The workflow's matrix is never narrowed in a
  commit.

## Dogfooding Workflow

- For every Cycle in a Wave, create one Manyhands ticket before creating its
  implementation plan. The ticket is the record for the complete Cycle
  lifecycle: planning, implementation, verification, review, and closure.
- After C3 is merged, create and update tickets with `manyhands-cli ticket create`
  and `ticket save` against the registered main checkout
  `/home/vhodges/work/src/manyhands`. Run from an up-to-date main with
  `devenv shell -- cargo run --locked --bin manyhands-cli -- …`; this ticket
  branch's implementation does not make C3 available on main before merge.
- Before `ticket save` of your own Cycle ticket, commit your owned edits to its
  `ticket.md`: the CLI save checkpoints into that ticket's active worktree.
- Add comments with `manyhands-cli comment add --repo
  /home/vhodges/work/src/manyhands --id <ID> --input <file> --non-interactive
  --json --request-id <ULID>`: it saves the comment, merges main into the ticket
  branch if main moved, and publishes the branch. With a passphrase-protected
  key, load the key into ssh-agent first (`ssh-add`, with `SSH_AUTH_SOCK` set in
  the environment the agent runs in): Manyhands then signs through the agent and
  a non-interactive run publishes. Without it the comment is saved and its
  publication stays pending until it is resumed at the owner's terminal. Close a ticket with `manyhands-cli ticket close
  --repo /home/vhodges/work/src/manyhands --id <ID>` from the registered main
  checkout, after review approval: it records `closed_at`/`closed_by`, merges the
  ticket's branch into main, publishes main, and removes the branch and worktree,
  so it replaces the separate merge and cleanup. With a passphrase-protected key it
  runs at the owner's terminal, or with the key loaded in ssh-agent, since
  otherwise a non-interactive run answers
  `unlock_required` (switched 2026-11-04 after the first real close,
  `01M6KD8E25BWXQKF4REYM1DZMC`; C5 decision 9). Saving status text `closed` is not
  lifecycle closure.
- Exception: `working-on-a-ticket` status edits and closure keep that skill's
  own procedure until it is revised.
- Perform all implementation work for a Cycle in the ticket's worktree and on
  its branch. Exception (owner decision, 2026-11-02, D4 only): D4's Lanes A,
  B and C may run in local lane worktrees branched from the ticket branch and
  merged back into it, never rebased, before review-ready.
- Add Manyhands comments to the ticket at implementation-plan checkpoints to
  record progress, decisions, blockers, verification results, and review-ready
  status.
- Close the ticket with `ticket close` only after the associated change receives
  code-review or PR approval; the close performs the merge.

## Working on a ticket

A ticket's branch and worktree already exist, created from some earlier point
on main, and other work may have landed since. Before starting any planning or
implementation, fetch the latest main and **merge** it into the ticket branch
from inside the ticket worktree (`git merge origin/main`). Ticket branches are
pushed, so never rebase them: a rebase rewrites published history. Never rebase
main onto the ticket branch either. Repeat the fetch and merge whenever main
moves during the Cycle, and check `git merge-tree --write-tree HEAD
origin/main` before calling the work review-ready.

## Factory workers

This project's factory runs agents on tickets in its queue
(`.manyhands/factory/`, the `manyhands-factory` skill). Each runs in a sandbox
with its own clone and data directory and no remote or key. When your prompt
says "Factory mode":

- Follow the working-on-a-ticket skill's factory mode. "Dogfooding Workflow"
  and "Working on a ticket" above do not apply: there is no registered main
  checkout, nothing is fetched or published, and the dispatcher closes the
  ticket. Pass your clone as `--repo`.
- Cargo still runs through Devenv: the factory gives workers the Nix daemon
  (`nix_daemon = true`). Run tests as
  `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test …`: no Manyhands
  sandbox that uses the network can start inside a worker's (sandboxes
  without network do nest), and the real-sandbox tests' shared start check
  needs one, so all of those tests (those that begin with `sandbox_or_skip`)
  skip there instead of failing. Name the skipped tests in your evidence. A
  ticket that changes `src/factory/` or the CLI's factory, agent and queue
  verbs (`src/bin/manyhands-cli/`) has those tests run outside the factory
  before its approval: say so in the review-ready comment.
- The checks of each role (owner decisions, 2026-12-12 and 2026-12-17): the
  implementer, at review_ready, runs the local CI tier and the area's own
  tests, by the table and case filters in Development; the reviewer reads the
  diff and the implementer's evidence and reruns by exact name only what it
  doubts; the person who sets `merge_approved` first checks the branch's CI
  run, which starts when the dispatcher publishes the branch after
  `review_ready` (the implementer cannot see it); the closer runs the static
  gates and `git merge-tree`, and the area's tests again only if main brought
  code since the review. The regression suite runs nightly.
- Never dispatch a workflow or push.

## Linux Toolchain

- Keep `devenv.nix`'s GPUI runtime library list and `env.LD_LIBRARY_PATH` in sync. GPUI dynamically loads Wayland; removing the loader path causes `NoWaylandLib` at startup even when the Nix packages are installed.
- Commit `Cargo.lock` after Cargo dependency changes and `devenv.lock` after Devenv input changes.
