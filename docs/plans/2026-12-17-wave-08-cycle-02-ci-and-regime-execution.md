# Wave 08 Cycle 02 Execution Ledger

Ticket: vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`), branch `manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. Cycle document `01MA2P44YM7ME3PMQ8KDGCG81F`, design `01MA2P4Q7HZVAYG4YEJARAH3XW`, plan `01MA2P59D49VSTNTCFJXXYJGP3`, approved at revision 3 with the approval's edits in revision 4 (decision 15), promoted to main. This ledger is not a managed document.

Execution: inline, by a session (decision 15). Implementation authorized 2026-12-17, to start once Cycle 01 had merged (decision 16).

## Baseline

- 2026-12-17, Task 0. Cycle 01 (vh-4nrmr, `01MA27VT2WFKFC4HW19T9J51Q1`) closed at 22:28:05Z; main `397e8372` ("Integrate closed ticket 01MA27VT2WFKFC4HW19T9J51Q1") holds `tests/e2e.rs` and `tests/e2e/`. `git merge origin/main` into the ticket branch: HEAD `fed723d5` before, `81bbd7f9` after, no conflict; `merge-base --is-ancestor 397e8372 HEAD` holds. The status save `in_progress` is `68515bf7`.
- Cycle 01's comments (vh-4nrmr): no serial fallback (its decision 7 not taken): `e2e` is a libtest target that runs its five journeys in parallel, so it is not an SSH-harness target, though it mounts `tests/support/ssh_harness.rs`, `ssh_privacy.rs`, `ssh_remote.rs` and `tests/support/mod.rs`. Its measurements, in a factory sandbox: the target's run about 9.1 s to 9.2 s (serial 32.6 s); after `touch src/lib.rs`, build and run 21.8 s; first build of the target in a fresh clone 1 min 11 s, after the CLI's build. Its command was `cargo test --all-features --locked --test e2e`; this Cycle's is `cargo test --locked --test e2e` (departure 2).
- Design Part G, the record steps against the published skills: J2.4 (`ok`, main `history_unknown`), J2.6 (`ok`, main `current`), J4.4 (`materialized`) and J5.4 (outcome `partial`, code `unlock_required`, exit 4, comment saved) all answered as the skills say. No published skill is wrong, so Task 5c has nothing to correct (departure 4). Two clarity points are proposed as follow-ups, not made: the comments skill's answer table (`skills/manyhands-comments/SKILL.md:96-104`) could name its first column "`outcome`, `code`", which Cycle 01's implementer misread once; and the keys skill's "A changed host key" (`skills/manyhands-keys-and-hosts/SKILL.md:146`) does not say that the stopped write finishes when its same request is sent again after `host replace`, which `tests/e2e/refusals.rs:113` shows (without `--confirm`).
- The design's Baseline Facts at `397e8372`: F-1's line citations of `.github/workflows/build.yml` all hold (the file is unchanged since `2f36d5cc`). Since `2f36d5cc` the only change to the regime's files is Cycle 01's `--test e2e` in AGENTS.md's fast-tier list (`AGENTS.md:56`); F-10's AGENTS.md line ranges hold. `packaging/tool-versions.env` still pins `RUST_VERSION=1.98.1`.
- Other builds: before the timing build no `cargo` or `rustc` process ran on the machine (only rust-analyzer's proc-macro servers), and the one peer session (Wave 7 Cycle 8 planning) was idle.
- An unfinished operation of another writer is in `operation list`: a `close` of vh-fcpb6 (`01M73V523V9Y51FVSC7CRZH839`, request `01MA33CDYME01GX5ZKEK34EDNT`, host `defiant`, pid 673906, `live` false, 22:53:58Z), Cycle 01's decision 8 close. Not this session's: left alone.

## Runs

### Task 0: the local warm estimate (decision 12)

In the ticket's worktree, its own cold `target/`, Devenv's Rust (`rustc 1.98.1 (48a229cea 2026-09-01) (built from a source tarball)`, `cargo 1.98.0`), on this 32-core machine with nothing else building. `-j4` stands for the runner's four cores; this machine's cores are faster than a hosted runner's, and the estimate leaves out the job's setup (checkout, apt, Rust, cache restore).

| Step | Command | Time |
| --- | --- | --- |
| dependencies, cold, untimed by plan | `cargo clippy --all-targets --all-features --locked -- -D warnings` (no `-j`) | 1 min 50 s (492 checked, 202 compiled); passed |
| lint job's crate, warm | `cargo clean -p manyhands`, then `cargo clippy --all-targets --all-features --locked -j4 -- -D warnings` | 111 s wall (only `manyhands` checked); passed |
| e2e dependencies, untimed by plan | `cargo test --locked --test e2e --no-run` | 57 s |
| e2e job's crate and run, warm | `cargo clean -p manyhands`, then `cargo test --locked --test e2e -j4` | 60.5 s wall: build 50.2 s, `5 passed`, finished in 10.16 s |

Estimate: each warm job spends about one to two minutes on the crate here, so a warm CI run is expected well under ten minutes, with the margin depending on the runner's speed and the setup steps. Task 2's cold run and main's second run after the close give the real numbers (K-5).

### Task 1: the toolchain check (K-4)

- `scripts/check-toolchain.sh` as design Part D, mode 755; `packaging/tool-versions.env` gains "Devenv's Rust must match; scripts/check-toolchain.sh checks it." (`scripts/release/workflow.py`, `notices.py` and `packaging/nix/package.nix` all skip `#` lines; `workflow.py tools` still writes `rust=1.98.1`, `cargo-about=0.9.3`).
- `devenv shell -- sh scripts/check-toolchain.sh`: exit 0. With `RUST_VERSION=0.0.0`: exit 1, "rustc 1.98.1 is not the pinned 0.0.0 (packaging/tool-versions.env)."; the file restored, its diff only the comment. A CRLF pin line reads as `1.98.1` after `tr -d '\r'`.
- AGENTS.md's static gates gain `devenv shell -- sh scripts/check-toolchain.sh` and `devenv shell -- sh scripts/check-cli-no-gpui.sh` (the latter: exit 0). The rest of AGENTS.md waits for Task 5a.

### Task 2: the CI workflow (K-1, K-5)

- `.github/workflows/ci.yml` as design Part A, the `e2e` job's steps written out (checkout without credentials; apt `git`, `openssl`, `libssl-dev`, `pkg-config`; the pinned tools, Rust with no components, the toolchain check; rust-cache `ci-e2e-<rust>`, saved only on main). The apt lists are one package per line, as Build's. `nix run nixpkgs#actionlint -- .github/workflows/*.yml` (actionlint 1.7.12): no finding, the YAML anchor included (U-6, locally).
- Commit `9035a25e`, published by `item sync` (`published`). The push started CI run [50179348059](https://github.com/vhodges/manyhands/actions/runs/50179348059) at 23:04:17Z: **green on the first run**, 333 s from creation to the last job's end. GitHub accepted the anchor (U-6 settled). No cache was found by either job (none saved yet: R-5); the cold numbers:

| Job | Total | Main steps |
| --- | --- | --- |
| Lint (Linux x86_64) | 329 s | apt 19 s, Rust 10 s, toolchain check 0 s, `cargo fmt --check` 40 s, no-GPUI check 2 s, clippy 247 s (dependencies and the crate) |
| End-to-end journeys (Linux x86_64) | 147 s | apt 24 s, Rust 8 s, toolchain check 0 s, `cargo test --locked --test e2e` 100 s: build about 84 s, `5 passed`, finished in 15.51 s |

- Against Task 0's estimate: the cold run already fits in ten minutes (5 min 33 s); the warm run, with dependencies restored, should be shorter still (the crate alone was 111 s and 60.5 s here). The warm number comes from main's second run after the close (K-5).
- R-3 settled: the `e2e` job's short apt list was enough. U-2 settled: Build's apt list (less the sandbox packages) is enough for `clippy --all-features` on Linux.

### Task 3: the regression workflow (K-2)

- `.github/workflows/regression.yml` as design Part B: cron `17 5 * * *` and dispatch; read-only; no cancelling; `timeout-minutes: 345`; `MANYHANDS_REQUIRE_SANDBOX=1`; Build's full apt list and AppArmor step; the pinned tools, Rust with clippy, the toolchain check; rust-cache `regression-<rust>`, saved only on main, `cache-on-failure: true`; `cargo test --all-features --locked --no-fail-fast`, then the desktop release lint under `!cancelled()`, with Build's comment on why it is not `--all-features`. `actionlint`: no finding.
- It cannot run before merge (F-11, departure 5): Task 6's Build `suite: regression` runs the same commands on this branch.

### Task 4: the Build workflow (K-3, K-8)

- `.github/workflows/build.yml` as design Part C: inputs `suite` (`ci`, `regression`) and `platforms` (`all` or one target); a `matrix` job that writes `include` with `python3` (the input passed through `env`, not interpolated into the script; an unknown value fails the job); the build job reads it with `fromJSON`, `fail-fast: false`; `timeout-minutes` 345 for regression, 120 for CI; checkout without credentials; `actions/setup-python@v5` (3.12, as Release) and `python -B scripts/release/workflow.py tools`; the pinned Rust with the target, clippy and rustfmt; the toolchain check with `shell: bash`; no cache; `MANYHANDS_REQUIRE_SANDBOX` 1 only for the regression suite on Linux. F-1's platform steps kept as they were. The release build, its check and the two old test steps removed.
- CI suite steps, each `!cancelled() && inputs.suite == 'ci'`: `cargo fmt --check` (Linux x86_64 only), the no-GPUI check, clippy `--all-features` for the target, `cargo test --locked --target <t> --test e2e` (K-8: `e2e` in Build). Regression suite: `cargo test --all-features --locked --no-fail-fast --target <t>`. The desktop release lint is one step under `!cancelled()`, so both suites run it.
- Additions not named by the design: `run-name: Build (<suite>, <platforms>)`, so the run list tells the two dispatches apart, and the `matrix` job's `timeout-minutes: 5`.
- `actionlint` (and again with `shellcheck` 0.11.0 on the path, which lints the `run` scripts): no finding; `shellcheck scripts/check-toolchain.sh`: no finding. The `matrix` script, run locally for `all`, `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin` and `bogus`: four entries, one, one, and exit 1 with "unknown platform: bogus".

### Task 5a: AGENTS.md and the area table (K-6, K-7, K-8, K-9)

- AGENTS.md: Development rewritten to design Part F (the static gates with the toolchain and no-GPUI checks; the real-sandbox note reworded; the local CI tier, the area's own tests and the green CI run at review-ready; the regression suite nightly; the transition rule for tickets that name the old tiers; new targets into the table; moving Rust), with a new subsection "The area's own tests" holding Part E's table and the case filters; Testing Strategy's review-ready line, plus the `e2e` journey rule and Cycle 01's L-5 caveat; "Native CI" replaced by "CI"; Factory workers' checks and "never dispatch a workflow or push". The old local test gate, fast-tier list, SSH-tier table, desktop and narrowing notes and the stopgap sentence with vh-fdp7z's "1 h 36 min" line are gone (K-9).
- The filter check: `devenv shell -- cargo test --all-features --locked --no-run` (all 43 executables), then each executable run with `--list` (the SSH runner prints its case names for `--list` and runs nothing, `tests/support/ssh_harness.rs:110-113`); counts are substring matches, as libtest and the runner filter. Every concrete filter selects at least one test.

| Filter | Tests | Note |
| --- | --- | --- |
| `--lib runtime::` | 1 | tightened from `runtime` (2, one in `repository::transport`) |
| `--lib canonical::` | 6 | tightened from `canonical` (27, 21 outside: `repository::remote`, `discovery`, `promotion` and others) |
| `--lib results` | 50 | all under `results` |
| `--lib forge::` | 4 | tightened from `forge` (13, 9 outside, `forget` among them) |
| `--lib skills::` | 4 | |
| `--lib factory::project_tests` | 1 | |
| `--lib drafts::` | 70 | tightened from `drafts` (72, 2 outside) |
| `--lib factory` | 267 | 19 outside (12 `repository::factory_writes_tests`, factory-related); kept |
| `--lib repository::tests` | 24 | |
| `--lib repository::native_resolution` | 2 | |
| `--lib repository::mutation` | 226 | |
| `--lib repository::read` | 97 | |
| `--lib repository::keys` | 17 | |
| `--lib repository::transport` | 48 | |
| `--lib repository::remote::` | 507 | |
| `--lib repository::local_sync` | 167 | |
| `--lib repository::integration` | 5 | |
| `--lib repository::closure` | 304 | |
| `--lib repository::promotion` | 247 | |
| `--lib repository::comment_publication` | 46 | |
| `--lib repository::remote_closure_comment` | 4 | |
| `--lib repository::context_retirement` | 162 | |
| `--lib repository::setup` | 39 | |
| `--lib repository::bridges` | 11 | |
| `--lib factory::workflow_tests`, `--lib factory::agent_tests` | 4, 5 | |
| `--bin manyhands-cli` | 414 | |
| `--bin manyhands startup_reporting::tests` | 5 | |
| `--test cli skills::`, `factory::`, `lifecycle::`, `retirement::` | 9, 40, 37, 2 | |
| `--test mutation_confirmation retirement::` | 1 | |
| `--test cli inventory::`, `exits::`, `recovery_tables::` | 6, 39, 5 | `exits::` also selects `authoring_exits::` (15) and `collaboration_exits::` (20), so the row names those through it |
| whole targets named | all exist and list tests | `read_characterization` lists 1, `#[ignore]`d |

| `mutation_remote` filter (811 cases) | Cases | | `cli_remote` filter (167 cases) | Cases |
| --- | --- | --- | --- | --- |
| `_close` | 178 | | `_close` | 40 |
| `c5_made_ready_` | 27 | | `_promote` | 20 |
| `d5_progress_a_closure` | 1 | | `c4_collaboration_` | 8 |
| `_promote` | 143 | | `c5_polling_` | 23 |
| `c4_comment_` | 35 | | `_sync_local` | 4 |
| `c5_poll_` | 90 | | `_resolve_local` | 4 |
| `c4_merging_` | 26 | | `c4_conflicts_` | 10 |
| `c4_republish_` | 26 | | `retirement_` | 1 |
| `c4_resume_` | 17 | | `observ` | 12 |
| `c5_lifecycle_tracking_` | 14 | | `approv` | 7 |
| `local_sync` | 10 | | `replac` | 4 |
| `c4_conflict_read_` | 23 | | `unlock` | 10 |
| `c4_resolution_` | 41 | | `onboard` | 3 |
| `retirement_` | 105 | | `interruption` | 46 |
| `_pin` | 13 | | `c4_exits_` | 3 |
| `approv` | 14 | | | |
| `unlock` | 11 | | | |
| `host_` | 21 | | | |
| `a_setup_branch` | 1 | | | |
| `pull_only` | 1 | | | |
| `a_resume_` | 18 | | | |
| `c5_cancel_` | 99 | | | |

- `mutation_remote`'s keys and transport row tightened: `pin` (15, 3 `retirement_f2_` neighbours, from "mapping" and "pins") became `_pin` (13, 1 neighbour), and `replac` (9, 7 of them retirement "replacement" cases) was dropped, since `host_` already selects its two host-key cases. Coverage unchanged: 761 of 811 cases match some filter before and after; 50 match none, as the design says. `cli_remote`: 152 of 167 match some filter.

### Task 5b: the other regime text (K-6)

- `.github/CONTRIBUTING.md` and `README.md`: the static gates with the toolchain and no-GPUI checks and `cargo test --locked --test e2e` instead of a bare `cargo test --all-features --locked`, pointing to AGENTS.md's "The area's own tests"; the whole suite runs nightly. `packaging/README.md`'s Build line: Build tests on Windows but builds no release binaries; Release does.
- Project-only skills: `implementing-a-cycle` (its opening, §3, and `verification-and-delivery.md`'s local evidence, review-ready rule, PR line, and "Native CI, after merge" rewritten as "CI and Build" with the one-platform dispatch procedure); `planning-a-cycle` (Global Constraints, the new-target line, `approval-and-handoff.md`'s authority and binding rules, `reviewer-briefs.md`'s key places, target table and AGENTS.md authority); `review-cycle-docs` (`review-matrix.md`'s platform and verification rows; `SKILL.md:30`, "Inspect source and CI only where they test a document claim", states no regime and stays); `working-on-a-ticket` (the opening's AGENTS.md exception, §4's testing block with the local CI tier and the desktop release lint, a new §7 step 2 for the green CI run (decision 8), factory mode's implementer checks with the note that it cannot see its CI run, step 7 without "1 h 36 min", "Never" without native CI; `formats.md`'s review-ready comment, reviewer brief and PR body).
- The plan's `grep` over AGENTS.md, `.github`, `README.md`, `packaging/README.md`, `.agents/skills` and `skills`: five hits, none a rule of the old regime: AGENTS.md's transition rule ("A ticket whose acceptance still names the old fast tier or SSH tier runs this regime instead"), two "found after merge" lines about the nightly run, "runs nightly after merge", and `packaging/README.md:39` ("After merge, with owner approval for the native run"), which is Release's dispatch and stays true. Published skills: no hit; `skills/` unchanged.

### Task 5c: published skills (K-8)

- Nothing to correct: Task 0 found every record step as the published skills state (departure 4). `skills/` is unchanged, so the drift test is not affected; the two clarity points stay proposed follow-ups.

### Task 6: the evidence runs (K-2, K-3)

- The owner approved both dispatches in chat (recorded in a ticket comment). Dispatched at 23:36Z on `93b96de4`: Build (ci, all) [50184686463](https://github.com/vhodges/manyhands/actions/runs/50184686463) and Build (regression, all) [50184697828](https://github.com/vhodges/manyhands/actions/runs/50184697828). The `run-name`, the `matrix` job (four entries) and the inputs worked; every job checked out without credentials, installed the pinned Rust 1.98.1 and passed the toolchain check, Windows' through `shell: bash` (no CRLF trouble).
- Build (ci, all), cold, completed 23:56Z, red. Per platform:

| Platform | Job | fmt | no-GPUI | clippy `--all-features` | `e2e` | desktop release lint |
| --- | --- | --- | --- | --- | --- | --- |
| Linux x86_64 | success, 9.2 min | pass, 0.7 min | pass | pass, 4.9 min | pass, 1.9 min | pass, 0.9 min |
| Linux aarch64 | success, 4.6 min | (Linux x86_64 only) | pass | pass, 2.2 min | pass, 1.1 min | pass, 0.5 min |
| macOS aarch64 | failure, 7.9 min | | pass | **fail**, 4.1 min | pass, 2.0 min | pass, 1.2 min |
| Windows x86_64 | failure, 19.1 min | | pass | **fail**, 12.5 min | **fail**, 3.7 min | **fail**, 1.8 min |

- Classified by design R-14; none is this Cycle's (no workflow or script step failed):
  - macOS clippy, the old code: two macOS-only lint errors in the library's tests, `unused_mut` at `src/factory/config_tests.rs:1708` and dead code `MissingTool::find_on` at `src/factory/sandbox.rs:53`. Follow-on ticket.
  - Windows clippy and desktop release lint, the old code (decision 14, larger than its count): the library fails with 13 Windows-only errors (dead code in `src/repository/transport/agent.rs`, unused imports `BTreeMap` and `NOTICE_ENVIRONMENT`, `large_enum_variant`, two `while_let_loop`), and the library's tests with 29 (more dead code, two `unused_mut`, two `set_readonly(false)`). Follow-on ticket.
  - Windows `e2e`, `e2e`'s (decision 13): 4 of 5 journeys pass; `collaborator::two_clones_share_and_retire` fails at `tests/e2e/collaborator.rs:112`: B's `poll once --retire-completed` answers `ok` but its one retirement is `refused`, `recovery_required`, `worktree_removal` `none`, `branch_removal` `none`. Follow-on ticket against `e2e` or the Windows retirement it found.

- Build (regression, all), Windows x86_64: failure after 17.6 min, no test ran. `cargo test --all-features --locked --no-fail-fast` stopped at compilation: the desktop binary's tests do not compile on Windows, `src/desktop/view/operations/retire_tests.rs:33` imports `FolderMode` and `superuser`, which `src/desktop/test_support/drafts.rs:377` gates on `#[cfg(unix)]` (three E0432 errors; U-3's risk: the old "Test the desktop" step never ran). The desktop release lint failed on the same 13 library lint errors as the CI suite. Old code: a follow-on ticket (D).

- Build (regression, all), Linux x86_64: failure after 274.8 min (the test step 272.8 min, inside the 345-minute timeout: U-5 for Linux). `MANYHANDS_REQUIRE_SANDBOX=1`. Every target ran (`--no-fail-fast`): `--lib` 2536 passed, 2 failed, 1 ignored (77.9 min); `--bin manyhands` 2111 passed (39.4 min; the desktop's tests run headless, U-3 for Linux); `--bin manyhands-cli` 414; every non-SSH integration target green (`cli` 557, `mutation_replay` 433, `e2e` 5, `editor_feasibility` 9, `read_characterization` 1 ignored, and the rest); all 11 SSH-harness targets green, 1535 cases (`mutation_remote` 811, `cli_remote` 167, `ssh_transport` 124, `remote_polling` 88, `document_promotion` 78, `ticket_closure` 77, `remote_synchronization` 70, `comment_publication` 41, `ssh_fixture` 35, `remote_merge_recovery` 29, `remote_observation` 15). The desktop release lint passed (1.4 min).
  - The two `--lib` failures are real-sandbox factory tests that read the host: `factory::host_tests::the_design_checkpoint` (`src/factory/host_tests.rs:4607`; experiments F-15 3, "resolv.conf through links", where the runner's systemd-resolved stub and disabled IPv6 left bwrap unable to create `/tmp/.../links/run-link`, and F-15 6, "pasta closes inherited descriptors", which found a descriptor open through pasta) and `factory::stage_tests::launch_hands_bubblewrap_its_descriptors` (`src/factory/stage_tests.rs:1237`: `ip` inherited descriptors 142 and 145, apparently the runner's own). The runner does start the real sandbox, since the other real-sandbox tests passed with it required (U-4 settled, R-9 holds). Old code meeting a new host: a follow-on ticket (H), to propose.

- Build (regression, all), macOS aarch64: failure after 296.0 min (the test step 294.2 min, inside 345: U-5 for macOS). Every target ran; six have failures, 73 tests in all, the old code on macOS (the 2026-11-23 Build already had macOS library failures): `--lib` 2484 passed, 11 failed (`repository::context_retirement` 7, `repository::remote::history` 2, `repository::integration` 1, `repository::local_sync` 1); `--bin manyhands` 2067 passed, 44 failed (`desktop::view::settings` 34, `desktop::view::workspace` 4, `desktop::view::conflict` 2, and one each in `shell`, `item`, `lifecycle`, `keyboard_tests`); `--bin manyhands-cli` 402 passed, 1 failed (`terminal::platform::tests::a_terminal_mode_is_restored_as_it_was_saved`); `cli` 549 passed, 1 failed (`skills::skills_install_previews_then_copies_then_is_already_applied`); `mutation_remote` 796 of 811 passed, 15 failed (13 `retirement_f2_*`, `retirement_quality_verified_history_survives_observer_completion_clear_attempt`, `c4_conflict_read_display_path`); `ssh_transport` 123 of 124, `verify_through_agent` failed. Every other target green; the desktop release lint passed (1.3 min). Old code: a follow-on ticket (I), to propose; the names are in the job log.

- Build (regression, all), Linux aarch64: cancelled at the job's 345-minute timeout (345.3 min, 05:22:14Z). The test step ran every target in 343.6 min and ended red on the same two `--lib` failures as Linux x86_64 (`factory::host_tests::the_design_checkpoint`, `factory::stage_tests::launch_hands_bubblewrap_its_descriptors`; ticket H); everything else green: `--lib` 2536 passed (86.6 min), `--bin manyhands` 2111 (48.5 min), `--bin manyhands-cli` 414, all non-SSH targets, all 1535 SSH cases. The desktop release lint started and was cancelled by the timeout after 0.8 min, so it has no result on aarch64 in this run. U-5: Linux aarch64's regression does not fit 345 minutes with the lint; a fact for Cycle 03 (vh-necew), whose obligations already include revisiting the 345-minute timeout.
- The regression run as a whole: [50184697828](https://github.com/vhodges/manyhands/actions/runs/50184697828), failure. Every failure is the old code's (design R-14): Windows D (no test compiled), Linux H (two host-dependent real-sandbox tests), macOS I (73 tests). None is this Cycle's workflow or script: on every platform the checkout, the pinned Rust, the toolchain check and the sandbox variable worked, and the Linux runners started the real sandbox. GitHub also warned that `actions/checkout@v4` and `actions/setup-python@v5` target Node.js 20 and are forced onto Node.js 24 (Release has the same pins).

- Follow-on tickets, filed on the owner's go-ahead in chat ("yes file the tickets"), each `open`, project `manyhands`, team `core`, published: (A) vh-g2tw6 `01MA39ZJNB71MGK87Q2Z5TW7ZC`, defect, Windows clippy; (B) vh-fq505 `01MA39ZS4FVKSDCKSP1RZV1Z4B`, defect, macOS clippy; (C) vh-8ntfh `01MA39ZZCB5C87J410J1F0J6V0`, defect, the Windows `e2e` retirement; (D) vh-648rh `01MA3A05R0MGTGTSK57MVNYKGR`, defect, the desktop tests on Windows; (E) vh-2cp89 `01MA3A0CB36MATQVKTK1697XA1`, task, review finding 5; (F) vh-qg7ez `01MA3A0JHEPW94WFSSKFHR6XRF`, task, review finding 11 (its proposed filter `desktop::model::editor_text` lists 6 tests); (G) vh-a7mda `01MA3A0RRKZYFXHGP1ZRGN20EV`, task, the two skill clarity points.

### Task 7: local checks and review round 1

- Local, at `93b96de4` (the Rust tree unchanged since `397e8372`), through Devenv, one command at a time: `cargo check --all-features --locked` 0 (44 s); `cargo fmt --check` 0; `cargo clippy --all-targets --all-features --locked -- -D warnings` 0 (68 s); `sh scripts/check-toolchain.sh` 0; `sh scripts/check-cli-no-gpui.sh` 0; `cargo test --locked --test e2e` 5 passed (9.92 s); the skills area's own tests, `cargo test --all-features --locked --lib skills::` 4 passed and `--test cli skills::` 9 passed. `git merge-tree --write-tree HEAD origin/main` clean; `origin/main` (`729062f9`) an ancestor of HEAD.
- CI on `93b96de4`: run [50182532144](https://github.com/vhodges/manyhands/actions/runs/50182532144), green.
- Independent review round 1 (a fresh general-purpose agent, the three documents and `git diff origin/main...HEAD`): 0 Blocking, 2 Important, 9 Minor.
  1. Important: four area-table rows (mutation, keys, transport, local sync) did not name the case filters the case table gives them. Fixed: each names "`mutation_remote` and `cli_remote` by their case filters"; ruling (1) extended.
  2. Important: working-on-a-ticket §7 checked CI before the last commits and the merge of main were pushed, and §1's table sent PR feedback through §4–6 only. Fixed: step 2 commits and pushes, then waits for the green run; step 3 sets `review_ready` and comments; §1 says §4–7.
  3. Minor: "never whole" for the two big targets contradicted the `tests/support/ssh_*` row. Fixed: "or a `tests/support/ssh_*` file changed".
  4. Minor: "SSH-harness target" was no longer defined. Fixed in the `tests/support/ssh_*` row: "the `harness = false` targets in `Cargo.toml`".
  5. Minor: Build's and Regression's suite steps run under `!cancelled()` even after a failed Rust install or toolchain check, so they could run on the runner's own Rust. Not changed: it is design Part C's condition, and changing `build.yml` now would leave the two dispatched evidence runs testing a file that is no longer the final one. Proposed as a follow-up (gate the suite steps on `steps.toolchain.outcome == 'success'`).
  6. Minor: AGENTS.md's CI bullet read as if document branches and tags were paths. Reworded.
  7. Minor: `verification-and-delivery.md` listed the static gates twice. Reworded.
  8. Minor: planning-a-cycle's final-task template lacked the CI gate. Added.
  9. Minor: `formats.md` required a CI link even when CI ignores every change. Added the alternative.
  10. Minor: "never dispatch a workflow" in working-on-a-ticket could forbid AGENTS.md's one rerun of a flaky run. Now "never dispatch Build or Regression", with the rerun named as no dispatch.
  11. Minor: `tests/fixtures/editor/` and `tests/fixtures/drafts/` match no row (a gap in design Part E; "when unsure, include it" covers them). Not added: a new row would widen the table. Proposed to the owner.

### Task 7: review round 2 (re-review of `9b22e585`)

- Findings 1, 2, 4 and 6 to 10 resolved; 5 and 11 accepted as follow-ups for the reasons given. Three new Minor findings, all fixed: (3, partly resolved) the two big targets also run whole when a `tests/support/` file they mount changes, not only `ssh_*` (the other-support row already makes such a file's users its own targets); a ragged wrap in that paragraph, reflowed; working-on-a-ticket §1's "then return to `review_ready`" was redundant with §7, removed.

### Task 6: follow-on tickets H and I, and Cycle 03

- On the owner's go-ahead in chat (2026-12-18, "File H and I, comment on 03"): (H) vh-pb7rv `01MA4A466ZVXG06QKC5NFM6KQN`, defect, the two factory real-sandbox tests on GitHub's Linux runners; (I) vh-8wpw1 `01MA4A4R6896D4H9XE0PJTA1ZK`, defect, the 73 macOS regression failures; both `open`, project `manyhands`, team `core`, published. A comment on vh-necew (Cycle 03) gives the regression run's per-platform times and that Linux aarch64 does not fit 345 minutes; published.

### Task 7: review-ready

- 2026-12-18. `origin/main` `729062f9`, an ancestor of HEAD; `git merge-tree --write-tree HEAD origin/main` clean.
- No Rust changed since the local CI tier ran at `93b96de4` (all green); `.agents/skills` changed after it (the review fixes), so the skills area's own tests ran again: `--lib skills::` 4 passed, `--test cli skills::` 9 passed.
- CI (decision 8, R-1): the latest run covering the last change CI does not ignore is [50187867648](https://github.com/vhodges/manyhands/actions/runs/50187867648) on `a6c674d1`, green; every later commit touches only `.manyhands/` and `docs/plans/`.

## Corrections

## Rulings

- Task 5a, AGENTS.md's area table: (1) the comment-publication, setup, mutation, keys, transport and local-sync rows name both targets' case filters (the last four after review round 1, finding 1), as the case-filter table already gives those areas filters in both targets; this makes the two tables agree and adds no target. (2) The desktop rows drop `--features desktop-test-support`, since every row runs with `--all-features`, which includes it. (3) The case counts stay in this ledger and the ticket comment, not in AGENTS.md, where they would go stale. (4) The filters tightened as the table above says (design Part E allows tightening, not widening).
