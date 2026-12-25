---
id: 01MA5ZV6HNXTT8VSQG4KS9K9MC
title: 'Wave 08 Cycle 04 Implementation Plan: The Regression Suite Passes On Every Platform'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 04 Implementation Plan: The Regression Suite Passes On Every Platform

> **For agentic workers:** a Claude Code session implements this plan, not the factory: it dispatches Build runs with the owner's approval and runs whole-suite measurements. Subagent-driven (decision 18): a controller session runs the dispatches, the ledger and runs A and B; implementers on Sonnet 5.5 high take one task each, and each task is reviewed independently. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Build passes with `suite=ci` and `suite=regression` on Linux x86_64 and aarch64, Windows x86_64 and macOS aarch64, every failure fixed at its cause or, where its subject is absent on a platform, gated with a reason the owner approves.

**Architecture:** A `pub(crate)` path-identity module in `src/repository/` and the product sites that use it, guarded by a source scan; canonical temporary roots in test support; setup and closure correct under `core.autocrlf=true`; `* text=auto eol=lf`; a truncating path in Settings; `factory setup`'s `platform_unsupported`; single-cause fixes and gates; a Windows-only nextest override; lint fixes; one workflow condition.

**Tech Stack:** Rust (library, desktop, CLI, tests), `git2`, GPUI Kit, `cargo-nextest` 0.9.143, GitHub Actions.

**Spec:** [Cycle 04 design](2026-12-19-wave-08-cycle-04-platform-failures-design.md), under the [Cycle document](../Cycles/wave-08-cycle-04-platform-failures.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **approved**, 2026-12-19 (decision 18): revision 4 (Cycle document `45a771d8`, design `f3064fed`, plan `6a480ef3`), with the approval's edits in revision 5. Revision 1 had two independent reviews, revisions 2 and 3 scoped re-reviews; revision 4's edits have not been independently reviewed, and retirement's change goes through a design checkpoint with a fresh reviewer before it is written (design Part B2). Execution: subagent-driven (decision 18). Implementation: authorized, 2026-12-19.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, and authorized implementation; the documents are promoted to main. The named edits are approved with them (decision 16). Task 0 does not start before.

**Where.** The ticket's worktree, `.manyhands/worktrees/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`, on `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Manyhands commands from the main checkout, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket or a `comment add`, and check `HEAD` equals `origin/manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Pushes run CI; a filtered run uses the pushed branch.

**Cargo.** Every local command through Devenv with `--locked` and `--all-features` for tests (AGENTS.md), so one build serves every step. One cargo or nextest command at a time on this machine (memory pressure ends the whole session).

**Tests.** Between steps: what the step wrote or changed, and the named failing tests it should fix, by exact name (`cargo test --all-features --locked --lib <path> -- --exact`, or `--test <target> <name> -- --exact`; an SSH case by its name and `--exact`), under run A's or run B's setting where they belong (design Conventions); and once at the end of each of Tasks 1, 2 and 5, the changed module's existing tests (decision 17). Runs A and B whole run only at the final SHA (decision 13), in the background with output to a log outside the tree and the exit status to a file, after the owner stops the factory (decision 10); the session waits without ending its turn. No sleeps.

**Dispatching.** Each Build dispatch needs the owner's approval: ask with its filter, platforms and cost, then wait (design R-10). Each filter below lists the design table rows it covers; its clauses are joined with `|` into the one expression Build passes to `-E`. Before a request, each clause is checked with `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<clause>'` and its count, which must not be zero, recorded in the ledger; a clause that selects nothing is rewritten by test path. A clause that names only tests gated to another platform (`#[cfg(windows)]`, `#[cfg(target_os = "macos")]`) counts zero on Linux; it is checked by reading the `cfg`, and the ledger says so.

**Stop rule.** After the filtered run of Task 4, a failure in a class the design does not name, a fix that changes a CLI answer, a schema or a golden fixture, and a change to sandbox policy each go to the owner as a plan amendment before they are built (design R-9).

**Gates.** A test is gated only where its subject is absent on a platform (decision 5; design R-6), with its reason in code, and listed in the ledger's gate list for the review-ready comment.

**Causes.** A failure with an unknown cause gets its cause in a ticket comment, and a test that fails without its fix, before the fix (design R-9). A new flake is proposed for a ticket and, with the owner's OK, a retry entry.

**Ledger.** `docs/plans/2026-12-19-wave-08-cycle-04-platform-failures-execution.md` on the ticket branch: each task's commits, each run (local or filtered) with its result, each cause found, each test edit beyond E-1 to E-28 with its kind (decision 16), the gate list, corrections and rulings in execution.

**Ticket.** Status `in_progress` (set 2026-12-18), `review` at review-ready, `done` before `ticket close`. A comment at the end of each task.

**Commits.** Each ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File or area | Task |
| --- | --- |
| `src/repository/path_identity.rs`, `path_identity_tests.rs`, `src/repository.rs` (`mod`); `src/repository/local_sync/{observe,recover}.rs`; `src/repository/{cleanup.rs,promotion/observe.rs,remote/sync.rs}`, `context_retirement/instance.rs` (F-4's site) | 1 |
| `src/repository/context_retirement/{execution,instance,run,preserve,reentry,source}.rs` and their callers in `src/repository/mutation/bind/abandon.rs`; `instance_tests.rs` (E-28), `execution_tests.rs` (E-26); the scan in `path_identity_tests.rs` and the sites it reports (design Part B's last row) | 2 |
| `tests/support/*`, `src/desktop/test_support/fixtures.rs`, the test files of E-7 to E-12 and E-27 | 3 |
| `.gitattributes`; `src/repository/setup/`, `src/repository/closure/`, `src/repository/context_retirement/` and their tests (design Part E) | 4 |
| `src/desktop/view/settings/repositories/manage.rs` or `repositories.rs`, `repositories_manage_tests.rs` | 5 |
| the macOS single-cause files (E-13 to E-18) | 6 |
| `src/factory/setup.rs`, the factory's setup tests (E-19), `src/repository/keys/`, `.config/nextest.toml`, and what the Task 4 run leaves | 7 |
| `src/factory/stage_tests.rs`, `src/factory/host_tests.rs` (or the hands sandbox's launch), `confirm_tests.rs`, `edit_done_tests.rs` | 8 |
| the lint sites of vh-g2tw6 and vh-fq505; `.github/workflows/build.yml`, `regression.yml` | 9 |
| `AGENTS.md` | 10 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] Merge `origin/main`; re-check every path and line the design cites (record corrections C-n in the ledger; none changes a decision or ruling without the owner).
- [ ] Start the ledger: base SHA, the inventory runs (50331970003, 50365398322), runs A and B (checkpoint 3), the design's tables as the to-do list.
- [ ] `devenv shell -- cargo check --all-features --locked` clean; comment on the ticket.

### Task 1: The Module And Its First Sites (design Parts A, B; K-2, K-3)

- [ ] Write `path_identity_tests.rs`'s table for `canonical`, `is_at`, `same` and `registered_at` (every platform's rows; the Windows and macOS rows under `cfg`); run by exact name: fails to compile.
- [ ] Write `path_identity.rs` with those four functions and declare it; the Linux rows pass.
- [ ] Use them at the local-sync sites (`observe.rs`, `recover.rs`; R-13, R-14, R-16) and at F-4's four sites as design Part B's rows say (`remote/sync.rs:685` through `is_at`; `instance.rs:323-329` through `same` until Task 2), so no function is unused.
- [ ] Once (decision 17): `--lib repository::local_sync`, `--lib repository::cleanup`, `--lib repository::promotion`, `--lib repository::remote::sync` and `--lib repository::context_retirement::instance` stay green.
- [ ] `cargo clippy --all-targets --all-features --locked -- -D warnings`; commit; publish; comment with the changed sites.

### Task 2: Retirement And The Scan (design Parts A, B, B2, C; K-2 to K-4)

- [ ] Add `under` and its rows (refused tails, an unresolved link) to the table; they fail, then pass.
- [ ] Write the O-3 test (design Part B2): a new `#[cfg(test)]` hook right after `plain_registration_path(git.commondir(), true)` in `require_registration_identity` (`execution.rs` about 113) replaces `.git` with a link to a directory inside the root; the retirement refuses. It passes before the change (today's walks refuse) and must keep passing; the hook moves into the new helper, right after its `is_at`.
- [ ] Design checkpoint: a ticket comment lists each Part B2 function (`identity()` and `compare_local_proof`'s `HEAD.lock` among them) with its new signature and every caller (`execution.rs`, `instance.rs`, `run.rs`, `preserve.rs`, `reentry.rs`, `source.rs`, `mutation/bind/abandon.rs`), and the paths that keep their form, against outcomes O-1 to O-6; a fresh read-only reviewer checks it against Part B2 before any code changes. Findings are resolved first.
- [ ] The change, as the checkpoint says: one helper checks `is_at(git.commondir(), &root.join(".git"))` and returns `under(&root.join(".git"), tail)`; every Part B2 function uses it; `instance.rs:323-328` becomes `is_at(linked.path(), &admin)`; E-28 for the test callers; E-26 for the `mklink` tests.
- [ ] Once (decision 17): `--lib repository::context_retirement` stays green on Linux, every refusal test and the O-3 test included.
- [ ] Write `scan(root)` and its two tests (design Part C): the planted-line table first (fails: no scan), then the scan; the tree test lists what remains: each is converted (design Part B's last row), allowlisted as same-source with its reason, or added to Part B's table in a ticket comment.
- [ ] Clippy; commit; publish; comment.

### Task 3: Test-Side Paths (design Part D; K-5)

- [ ] `canonical_temp_dir()` in `tests/support/mod.rs` and beside the module (R-4).
- [ ] E-1 to E-12 and E-27, one file at a time; after each, its target's run-B failures by exact name under run B's setting. Run B's 26 all pass by name at the end (ledger lists them).
- [ ] Clippy; commit; publish; comment.

### Task 4: Line Endings (design Part E; K-6, K-7)

- [ ] `git ls-files --eol | awk '{print $1, $NF}' > before`; add the `.gitattributes` line; `git add --renormalize .` stages only `.gitattributes`; the same listing `> after` is identical; `python3 -B -m unittest discover -s scripts/release/tests` passes (ledger).
- [ ] For each of F-8's six tests: run it by its full path under run A's setting; state its cause (product or test) in a ticket comment; fix it (no pinning, K-6); it passes with and without the setting.
- [ ] The audit (design Part E): every disk-against-blob byte comparison in `setup/`, `closure/` and `context_retirement/`, listed in a ticket comment; the checkout-then-retire test under run A's setting, which fails first; each comparison made correct; the test passes.
- [ ] Clippy; commit; publish; comment.
- [ ] Ask the owner to approve one filtered run, `platforms=all` (or Windows and macOS separately), covering Tasks 1 to 4: `binary_id(manyhands) & (test(~repository::path_identity) | test(~repository::local_sync::) | test(~repository::context_retirement::) | test(~repository::closure::run_tests::pull_request::lifecycles) | test(~repository::promotion::) | test(~repository::setup::) | test(~repository::remote::history) | test(~repository::remote::sync::tests) | test(~repository::integration::) | test(~factory::workflow_tests) | test(~factory::agent_tests))` plus `binary_id(manyhands::cli) & (test(~local_sync::) | test(~retirement::) | test(~skills::) | test(~recovery_tables::) | test(~inventory::) | test(~exits::))`, `binary_id(manyhands::mutation_replay)`, `binary_id(manyhands::read_items)`, `binary_id(manyhands::read_status)`, `binary_id(manyhands::drafts)`, `binary_id(manyhands::document_promotion)`, `binary_id(manyhands::mutation_contract)`, `binary_id(manyhands::mutation_confirmation)`, `binary_id(manyhands::e2e)`, `binary_id(manyhands::cli_remote)`, `binary_id(manyhands::mutation_remote) & (test(~retirement_) | test(~c4_) | test(~c5_))` and `binary_id(manyhands::bin/manyhands) & (test(~conflict) | test(~operations::attention) | test(~services::scheduler) | test(~desktop::view::documents::tests) | test(~desktop::view::tickets::tests) | test(~settings) | test(~a_case_variant_of_git_is_refused))` and `binary_id(manyhands::cli) & test(=factory::the_reads_change_nothing)`: design Part F's Windows rows 1 to 7 and its last row's named tests, macOS's `/var` row, and Part A's Windows and macOS rows. Record what passes and what still fails; apply the stop rule.

### Task 5: The Manage Button (design Part F; K-8)

- [ ] Write the long-path test in `repositories_manage_tests.rs`; run it by exact name: it fails (the button not visible).
- [ ] Change the row (design Part F, R-12); the test passes.
- [ ] Once (decision 17): the existing `desktop::view::settings`, `desktop::view::workspace::settings_sheet` and `desktop::view::keyboard_tests::settings` tests pass on Linux.
- [ ] The desktop release lint (`cargo clippy --locked --features desktop --bin manyhands -- -D warnings`); commit; publish; comment.

### Task 6: macOS's Single Causes (design Part F's macOS table; K-9)

- [ ] E-13 (the `secondary-enter` tests by exact name on Linux, where they must still pass), E-14, E-17, E-18 as the table says.
- [ ] E-15 and E-16 as the table says, each gate in the ledger's list.
- [ ] Clippy; commit; publish; comment.
- [ ] Ask the owner to approve a filtered macOS run of Tasks 5 and 6's tests and every macOS failure the Task 4 run left: `binary_id(manyhands::bin/manyhands) & (test(~settings) | test(~shell::title) | test(~conflict) | test(~resolve_sheet) | test(~keyboard_tests::settings))`, `binary_id(manyhands::bin/manyhands-cli) & test(~terminal::platform)`, `binary_id(manyhands::ssh_transport) & test(=verify_through_agent)`, `binary_id(manyhands::mutation_remote) & test(=c4_conflict_read_display_path)`, `binary_id(manyhands) & (test(~repository::context_retirement::instance::tests) | test(~checkout_write_tests))` and the names the Task 4 run left. What still fails is diagnosed (R-9) and fixed in this task, within the stop rule.

### Task 7: Windows's Single Causes (design Part F's Windows table, Part G; K-10, K-11)

Known items first:

- [ ] Decision 15: `factory setup` stops with `SetupStop::Failed { code: ResultCode::PlatformUnsupported, … }` on `LockError::Unsupported` (R-15); E-19's tests assert it on Windows and today's behaviour on Unix; the Unix side by exact name.
- [ ] R-8: the Windows-only key-store test in `src/repository/keys/`, under the CLI tests' environment variables.
- [ ] Part G: the Windows-only override; `cargo nextest show-config test-groups --profile regression --all-features --locked` and `cargo nextest list --profile regression --all-features --locked` succeed.
- [ ] Clippy; commit; publish; comment.
- [ ] Ask the owner to approve a filtered Windows run: `binary_id(manyhands) & test(~repository::keys::)`, `binary_id(manyhands::cli) & (test(~keys::) | test(~mutation::) | test(~human::) | test(~privacy::) | test(~factory::))`, `binary_id(manyhands::bin/manyhands-cli) & test(~dispatcher::tests)`, `binary_id(manyhands::remote_polling) & test(~factory_)`, the six entry-limit tests (Part G's filter), and every Windows failure the Task 4 run left (design Part F's last two Windows rows), by name.

Then the rest:

- [ ] The key store's cause, from that run: fixed in `KeyStore` (R-8; to the owner if it changes where keys are stored); the CLI key tests pass.
- [ ] Each failure left: its cause in a ticket comment (R-9), its fix, its test by exact name on Linux where its cause reproduces there; within the stop rule.
- [ ] Clippy; commit; publish; comment; ask the owner to approve a filtered Windows run of what was fixed. Repeat until none is left but gates.

### Task 8: GitHub's Linux Runners (design Part F's Linux paragraph; K-12)

- [ ] For each of vh-pb7rv's two tests, the three `edit_tests::done` tests and `confirm_tests.rs:387`: a local reproduction that fails first (design Part F), recorded in the ledger.
- [ ] Fix each at its cause: the hands sandbox's launch or E-20 (U-6); E-21, or the owner for a sandbox-policy change (stop rule); E-22; E-23. Each passes its reproduction.
- [ ] Clippy; commit; publish; comment.
- [ ] Ask the owner to approve a filtered run on `x86_64-unknown-linux-gnu` and on `aarch64-unknown-linux-gnu` of these six tests.

### Task 9: Lints And The Toolchain Condition (design Part H; K-13, K-14)

- [ ] Each lint error of vh-g2tw6 and vh-fq505, gated or fixed (E-24 for test-only code); `cargo clippy --all-targets --all-features --locked -- -D warnings` and the desktop release lint clean on Linux.
- [ ] K-14 in `build.yml` and `regression.yml` (design Part H's steps); `nix run nixpkgs#actionlint -- .github/workflows/build.yml .github/workflows/regression.yml` clean.
- [ ] Commit; publish; comment.
- [ ] Ask the owner to approve Build `suite=ci`, `platforms=all`. All four green (K-13; K-14's healthy path).

### Task 10: AGENTS.md (design Part I)

- [ ] The Testing Strategy lines and the two area-table rows; commit; publish.

### Task 11: The Regression Evidence (K-16)

- [ ] Ask the owner to approve Build `suite=regression`, `platforms=all`. Every job green inside its timeout, or a failure handled by the Causes and Gates rules and the stop rule. A Linux x86_64 job cut off by its timeout is rerun once with the owner's approval; if cut off again, its `regression_timeout` becomes 345 (decision 14) and the run is repeated with approval.

### Task 12: Review-Ready, Review And Close

- [ ] Fetch and merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean; the static gates; the local CI tier; the desktop release lint.
- [ ] Runs A and B whole at this SHA (decision 13), the owner having stopped the factory: run A fails only vh-w0nd1's 24, run B nothing.
- [ ] The latest CI run green.
- [ ] Review-ready comment: each K-row's evidence; each cause, with the test that fails without its fix; the gate list for the owner's approval (K-15); the test edits beyond E-1 to E-28 (decision 16); the folded tickets' state; ticket status `review`.
- [ ] Independent review of the whole branch; fixes; re-review of the fix diff. After a fix or a merge of main: its tests by exact name, and runs A and B again if product or test code changed (design Testing); K-16's runs again if a fix touched what they cover, with the owner's approval.
- [ ] After approval: comments on the folded tickets (vh-nnt39's: its failures fixed, open for Cycle 06); the Wave 08 boxes noted for the owed save; status `done`; `ticket close` of this ticket, and of each folded ticket except vh-nnt39, each after the owner sees its preview.

## Plan Self-Review

| Row or ruling | Task |
| --- | --- |
| K-1 | done (decision 2) |
| K-2 | 1, 2 |
| K-3, R-2, R-13, R-14, R-16 | 1, 2 |
| R-1, Part B2 (O-1 to O-6, the checkpoint) | 2 |
| K-4, R-11 | 2 |
| K-5, R-4 | 3 |
| K-6 (with the audit), K-7, R-5 | 4 |
| R-3 | none: no change (design F-5) |
| K-8, R-12 | 5 |
| K-9, R-6 | 6 |
| K-10, R-8, R-15 | 7 |
| K-11, R-7 | 7 |
| K-12 | 8 |
| K-13, K-14 | 9 |
| Part I | 10 |
| K-16, R-10, decision 14 | 4, 6, 7, 8, 9, 11 |
| R-9, the stop rule | 4, 6, 7, 8 |
| K-15, decision 13, Gates | 12 |
| Decision 17 | 1, 2, 5 |
