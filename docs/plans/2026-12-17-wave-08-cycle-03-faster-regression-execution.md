# Wave 08 Cycle 03 Execution Ledger

Ticket: vh-necew (`01M6RAA5FF2FN3M52QS8TW409W`), branch `manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Cycle document `01MA2X10VJ3HDD8V50VV8B3MDJ`, design `01MA2X1JFJAJ5Y148HR5C6VK12`, plan `01MA2X25T2XN6HHDDXC86QZ84Y`, approved at revision 3 with the approval's edits in revision 4 (decision 11), promoted to main. This ledger is not a managed document.

Execution: inline, by a session (decision 11). Implementation authorized 2026-12-17, to start once Cycle 02 had merged (decision 12).

## Baseline

- 2026-12-18, Task 0. Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`) closed; main `ed153223` ("Integrate closed ticket 01M4R1K5VRSRXFM58VQCTQ9F3W") holds `.github/workflows/ci.yml`, `regression.yml`, the reworked `build.yml`, `scripts/check-toolchain.sh` and AGENTS.md's regime text. `git merge origin/main` into the ticket branch: HEAD `01b7eb35` before, `762caf2d` after, no conflict; `merge-base --is-ancestor ed153223 HEAD` holds.
- The design's Baseline Facts at `ed153223`: F-2's and F-3's lines in `tests/support/ssh_harness.rs` hold (`run_mode` at `:66`, the child mode `:74-89`, the refusal `:90-95`, the list and count lines `:110-112`, `:129`, `parse_options` `:316-344`, `runner_options_regression` `:345-362`). Every F-4 case name is registered where the design says (`ssh_fixture.rs:66-72`; `remote_polling.rs`; `ssh_transport/poll.rs`; `cli_remote/{lifecycle,polling,conflicts,unlock,interruption}.rs`); `cli_remote/interruption.rs` registers 46 names containing `interruption`, six of them lost-stdout cases. F-10: the old regression command is in exactly the three places, `AGENTS.md:64`, `.github/workflows/regression.yml:79` and `.github/workflows/build.yml:184` (`grep -rn no-fail-fast` over AGENTS.md, `.github`, both skill trees, README.md and `docs/*.md`).
- The flakes (F-7): no open ticket covers any of them. Two closed tickets mention three of the desktop names in passing (vh-k80r9, vh-nm6hs); vh-7ezxq (closed) is the earlier closure checkpoint flake. Task 3 proposes the two tickets.
- GitHub: Regression (`regression.yml`) has never run (it reached main with Cycle 02's close; its first scheduled run is 05:17Z on 2026-12-19). The GitHub baseline is Cycle 02's Build `regression` run on all platforms, [50184697828](https://github.com/vhodges/manyhands/actions/runs/50184697828), cold: Linux x86_64 274.8 min (test step 272.8 min, `--lib` 77.9 min, `--bin manyhands` 39.4 min); Linux aarch64 hit the 345-minute timeout (test step 343.6 min); macOS aarch64 296.0 min (test step 294.2 min); Windows x86_64 no timing, since the desktop binary's tests do not compile there (vh-648rh, open), so no test ran. The first nightly Regression run is added when it exists.
- The local baseline (F-9, not rerun): the full suite 15,669 s wall clock with the build, factory stopped, `--lib` 5,675 s (2026-12-14); the eleven SSH targets 6,088 s (1 h 41 min, 2026-12-08).

## Runs

### Task 0: the count baseline (K-7)

- Build of the eleven SSH targets on the merged base `762caf2d`, the worktree's own cold `target/`, nothing else building: `devenv shell -- cargo test --all-features --locked --no-run --test <each of the eleven>`, 10:57:50Z to 11:00:45Z (2 min 55 s), exit 0.
- Each target's `cargo test --all-features --locked --test <target> -- --list`, lines ending in `: test` counted raw (`grep -c ': test$'`); the names are kept outside the tree. Every list ends with one more line, `0 SSH cases passed` (F-2's count line).

| Target | Cases (Task 0) | F-9 |
| --- | --- | --- |
| `ssh_fixture` | 35 | 35 |
| `cli_remote` | 167 | 167 |
| `ssh_transport` | 124 | 124 |
| `remote_observation` | 15 | 15 |
| `remote_synchronization` | 70 | 70 |
| `remote_merge_recovery` | 29 | 29 |
| `mutation_remote` | 811 | 811 |
| `comment_publication` | 41 | 41 |
| `remote_polling` | 88 | 88 |
| `document_promotion` | 78 | 78 |
| `ticket_closure` | 77 | 77 |
| **all** | **1,535** | **1,535** |

## Decisions In Execution

13. **The flake tickets** (owner, 2026-12-18): file both of the Cycle document's tickets, one for the six desktop tests and one for the closure checkpoint test. Rejected: one ticket for all seven; holding off.
14. **vh-648rh folded into this Cycle** (owner, 2026-12-18): the desktop binary's tests do not compile on Windows (vh-648rh), so Windows' Build `regression` run would stop at compilation and decision 5's Windows gate would hold without a test run. This branch fixes it, and vh-648rh closes with Cycle 03. Rejected: fixing it first elsewhere; leaving the desktop tests out on Windows; accepting the compile stop. Consequences: the plan's check that `git diff --stat origin/main...HEAD -- tests src` lists only `tests/support/ssh_harness.rs` (Task 8) also lists the desktop test files of the fix, and named edit E-2 below.

## Named Edits In Execution

E-2 (decision 14). The Windows job of [50184697828](https://github.com/vhodges/manyhands/actions/runs/50184697828) stops at three E0432 errors, each an unconditional import of `FolderMode` and `superuser`, which `src/desktop/test_support/drafts.rs:377-406` defines only under `cfg(unix)`: `src/desktop/view/operations/retire_tests.rs:33`, `src/desktop/view/polling_privacy_tests.rs:104` and `src/desktop/view/quit_tests.rs:27`. The tests that use them in `retire_tests.rs` (`retire_flush_failure_submits_nothing`, `retire_after_a_quit_closed_its_question`) and `quit_tests.rs` (`quit_freezes_scheduler`) are already `#[cfg(unix)]`, so their imports are gated the same way. `polling_privacy` (`polling_privacy_tests.rs:533`) is not: its read-only drafts folder (`FolderMode::set(…, 0o500)`, `:825`) is a Unix mode, so its module, which holds only that test and its helpers (`layers`, `repositories`), is mounted only on Unix (`src/desktop/view/mod.rs:33`, `unix` added to its `cfg`), which also keeps the helpers from being dead code on Windows. It has never compiled on Windows, so no Windows coverage is lost. Whether other errors hid behind these three is seen only on Windows (Task 7's Build run).

### Task 1: nextest in Devenv (K-2)

- `devenv.nix`'s `packages` gains `cargo-nextest` after `gh`, with a comment. `devenv shell -- cargo nextest --version`, 11:06:03Z to 11:06:10Z (7 s, so fetched from a binary cache, not built: U-6 settled): `cargo-nextest 0.9.143`, `release: 0.9.143`, `host: x86_64-unknown-linux-gnu`. `devenv.lock` unchanged.

### Task 2: the harness speaks nextest (K-1, E-1)

- E-1 first: `runner_options_regression` extended as design Testing (the `CASES` static it reads, set in the case child, came with it so it compiles). `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact`: **failed** as expected, at `tests/support/ssh_harness.rs:373` (`--list --format terse` refused, exit 2).
- Design Part A in `parse_options` and `run_mode`: `--format terse` (both spellings; any other value refused), `--ignored`, `--list` recorded in the options; list mode prints only `<case>: test` lines and returns (none with `--ignored`); run mode with `--ignored` runs nothing and prints `0 SSH cases passed`; under `NEXTEST` an `--exact` name that matches no case prints "no SSH case is named <name>" and exits 1. E-1 again: **passed**.
- By hand on the built `ssh_transport` binary: `--list --format terse` 124 lines, none other, exit 0; `--list --format=terse` the same; `--list --format terse --ignored` 0 bytes; `--list --format json` "unsupported SSH runner options", exit 2; `NEXTEST=1 … --exact no_such_case --nocapture` exit 1 with the message; without `NEXTEST` exit 0 (`0 SSH cases passed`); `--ignored` exit 0; `--list runner_options` one line.
- `devenv shell -- cargo nextest list --all-features --locked -E 'binary_id(manyhands::ssh_fixture)'`, which built every test target first (2 min 14 s), exit 0: 35 `ssh_fixture` cases, the same names as Task 0's list, no parse error.
- The static gates, on the tree with both this task's change and E-2's (11:10:42Z to 11:13:45Z): `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `sh scripts/check-toolchain.sh`, `sh scripts/check-cli-no-gpui.sh`, all through Devenv: exit 0.

### vh-648rh: the desktop tests compile on Windows (decision 14, E-2)

- As E-2: `retire_tests.rs` and `quit_tests.rs` import `FolderMode` and `superuser` in their own `#[cfg(unix)] use`, as `edit_quit_tests.rs:18-19` already does; `polling_privacy_tests` is mounted with `unix` in its `cfg`. On Linux nothing changes: the static gates above compiled every desktop test. Windows is checked by Task 7's Build run.

### Task 3: the configuration, the count check and the script (K-3, K-5, K-7)

- Flake tickets (decision 13), filed and published 2026-12-18 after the search in Task 0: **vh-ewntb** (`01MA4DFZGECDNYK22M05QARWG2`), the six desktop tests; **vh-tcnyx** (`01MA4DG3GW4JPSGC40PJWAME0Q`), the closure checkpoint test, citing `confirmed_record` (`src/repository/closure/checkpoint_tests.rs:1147-1163`) and vh-7ezxq's fix `4260bc4d`. Both type `defect`, status `open`, project `manyhands`, team `core`, unqueued.
- `.config/nextest.toml` as design Part B, the slugs in the flakes' comment, the "design" references written "Cycle 03 design". Every line its comments cite was re-read on the merged tree and holds.
- `devenv shell -- cargo nextest show-config test-groups --profile regression --all-features --locked`: group `ssh-interruption` (max threads 1), 40 `cli_remote` members, none a lost-stdout case.
- `devenv shell -- cargo nextest list --profile regression --all-features --locked --message-format oneline -E '<filter>'`, each override's filter in turn: `ssh_fixture` 7 (`advertisement_timeout`, `authentication_timeout`, `exec_acknowledgement_timeout`, `handshake_timeout`, `progressing_transfer`, `recoverable_stall`, `transfer_timeout`); `remote_polling` 2; `ssh_transport` 1 (`poll_progress_stop`); `cli_remote` 16 (the ten named PTY and consent cases and the six lost-stdout cases). **26 run alone on Linux**, as design Part B says. The interruption group's filter: the same 40. The flakes' filter: 7 (one in `manyhands`, the lib; six in `manyhands::bin/manyhands`).
- All five commands and the JSON list below ran 11:15:18Z to 11:15:54Z, exit 0.
- **The count check** (design Part G, K-7): `cargo nextest list --profile regression --all-features --locked --message-format json` written to a file inside `devenv shell -- sh`; every `testcases` entry counted per binary: 43 binaries, **9,012** tests. Each SSH target's names compared as a set with Task 0's list: 11 targets, **1,535** cases, no difference. Each libtest binary's names compared with its own `<binary-path> --list --format terse` (lines ending `: test` or `: benchmark`): 32 binaries, **7,477** tests, no difference. No case main added since Task 0, so no addition to name.

| Binary | Tests | Binary | Tests |
| --- | --- | --- | --- |
| `manyhands` (lib) | 2,539 | `bin/manyhands` | 2,111 |
| `bin/manyhands-cli` | 414 | `cli` | 557 |
| `mutation_replay` | 433 | `mutation_confirmation` | 192 |
| `mutation_bridges` | 168 | `local_authoring` | 147 |
| `repository_enablement` | 110 | `read_items` | 96 |
| `discovery_rebuild` | 80 | `read_contract` | 75 |
| `canonical_foundation` | 69 | `mutation_contract` | 53 |
| `recovery_foundation_gate` | 52 | `drafts` | 51 |
| `key_material` | 39 | `shared_key_registry` | 39 |
| `read_repository` | 38 | `read_status` | 30 |
| `mutation_relationships` | 28 | `journal_rejection` | 26 |
| `read_credentials` | 25 | `read_comments` | 24 |
| `read_boundary` | 20 | `read_relationships` | 19 |
| `remote_reservation` | 13 | `session_credentials` | 12 |
| `editor_feasibility` | 9 | `e2e` | 5 |
| `key_storage` | 2 | `read_characterization` | 1 (ignored) |

- `scripts/slowest-tests.py` as design Part E (Python standard library; mode 755). On a three-case sample JUnit file with `N` 2: the two slowest as `seconds  binary  test`, then `12.500  in all, 3 tests`; with no argument or `N` not a positive number, the usage line and exit 2. Its run on a real JUnit file is Task 4's.
