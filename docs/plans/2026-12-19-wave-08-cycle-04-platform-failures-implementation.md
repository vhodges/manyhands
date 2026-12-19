---
id: 01MA5ZV6HNXTT8VSQG4KS9K9MC
title: 'Wave 08 Cycle 04 Implementation Plan: The Regression Suite Passes On Every Platform'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 04 Implementation Plan: The Regression Suite Passes On Every Platform

> **For agentic workers:** a Claude Code session implements this plan, not the factory: it dispatches Build runs with the owner's approval and runs whole-suite measurements. Inline (superpowers:executing-plans) or subagent-driven, as the owner chooses at approval. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Build passes with `suite=ci` and `suite=regression` on Linux x86_64 and aarch64, Windows x86_64 and macOS aarch64, every failure fixed at its cause or, where its subject is absent on a platform, gated with a reason the owner approves.

**Architecture:** A `pub(crate)` path-identity module in `src/repository/` and the product sites that use it, guarded by a source scan; canonical temporary roots in test support; filter-aware or pinned line endings in setup and closure; `* text=auto eol=lf`; a truncating path in Settings; single-cause fixes and gates; a Windows-only nextest override; lint fixes; one workflow condition.

**Tech Stack:** Rust (library, desktop, CLI, tests), `git2`, GPUI Kit, `cargo-nextest` 0.9.143, GitHub Actions.

**Spec:** [Cycle 04 design](2026-12-19-wave-08-cycle-04-platform-failures-design.md), under the [Cycle document](../Cycles/wave-08-cycle-04-platform-failures.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **draft**, revision 1, 2026-12-19. Not yet independently reviewed. Nothing in it is approved.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named edits (design E-1 to E-25) and the execution method, and authorized implementation; the documents are promoted to main. Task 0 does not start before.

**Where.** The ticket's worktree, `.manyhands/worktrees/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`, on `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Manyhands commands from the main checkout, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket or a `comment add`, and check `HEAD` equals `origin/manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Pushes run CI; a filtered run uses the pushed branch.

**Cargo.** Every local command through Devenv with `--locked`. One cargo or nextest command at a time on this machine (memory pressure ends the whole session). Runs A and B (design Conventions) are whole-suite runs: the owner stops the factory first (decision 10); they run in the background with output to a log outside the tree and the exit status to a file, and the session waits without ending its turn.

**Tests.** Between steps: what the step wrote or changed, and the named failing tests it should fix, by exact name (`--lib <path>` or `--test <target> <name> -- --exact`; an SSH case by its name and `--exact`), under run A's or run B's setting where they belong (`env XDG_CONFIG_HOME=<dir> …`, `env TMPDIR=<link> …`). The desktop's tests take `--features desktop` alone where AGENTS.md says. No sleeps.

**Dispatching.** Each Build dispatch needs the owner's approval: ask with its filter, platforms and cost, then wait (design R-10). Filters are nextest filtersets, for example `test(=repository::local_sync::record_tests::admission_rechecks_authority_in_its_creation_transaction) | binary_id(manyhands::mutation_remote) & test(~retirement_)`.

**Gates.** A test is gated only where its subject is absent on a platform (decision 5; design R-6), with its reason in code, and recorded in the ledger's gate list for the review-ready comment.

**Causes.** A failure with an unknown cause gets its cause in a ticket comment before its fix (design R-9). A new flake is proposed for a ticket and, with the owner's OK, a retry entry.

**Ledger.** `docs/plans/2026-12-19-wave-08-cycle-04-platform-failures-execution.md` on the ticket branch: each task's commits, each run (local or filtered) with its result, each cause found, the gate list, corrections and rulings in execution.

**Ticket.** Status `in_progress` (set 2026-12-18), `review` at review-ready, `done` before `ticket close`. A comment at the end of each task.

**Commits.** Each ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File or area | Task |
| --- | --- |
| `src/repository/path_identity.rs`, `path_identity_tests.rs`, `src/repository.rs` (`mod`) | 1 |
| `src/repository/local_sync/{observe,recover}.rs`, `src/repository/context_retirement/*`, `src/repository/{cleanup.rs,promotion/observe.rs,remote/sync.rs,remote/state.rs}`, `src/repository.rs` (`read_registration`) | 2 |
| `tests/support/*`, `src/desktop/test_support/fixtures.rs`, the test files of design E-7 to E-12 | 3 |
| `.gitattributes`; `src/repository/setup/`, `src/repository/closure/`, `src/repository/context_retirement/` and their tests (design Part E) | 4 |
| `src/desktop/view/settings/repositories/manage.rs`, `repositories_manage_tests.rs` | 5 |
| the macOS and Windows single-cause files (design Part F), `.config/nextest.toml`, `src/bin/manyhands-cli/admin.rs`, `src/repository/keys/storage.rs` | 6, 7 |
| `src/factory/stage_tests.rs`, `src/factory/host_tests.rs` (or the factory's sandbox launch), `confirm_tests.rs`, `edit_done_tests.rs` | 8 |
| the lint sites of vh-g2tw6 and vh-fq505; `.github/workflows/build.yml`, `regression.yml` | 9 |
| `AGENTS.md` | 10 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] Merge `origin/main`; re-check every path and line the design cites (record corrections C-n in the ledger, none changing a decision or ruling without the owner).
- [ ] Start the ledger: base SHA, the inventory runs (50331970003, 50365398322), runs A and B, the design's tables as the to-do list.
- [ ] `devenv shell -- cargo check --all-features --locked` clean; comment on the ticket.

### Task 1: The Path-Identity Module And The Scan (design Parts A, C; K-2, K-4)

- [ ] Write `path_identity_tests.rs`'s table first (Part A's rows for every platform; the Windows and macOS rows under `cfg`), and the scan test with its allowlist; run them by exact name: they fail to compile, then fail.
- [ ] Write `path_identity.rs` (four functions) and declare it; the unit tests pass on Linux.
- [ ] Run the scan: it lists every raw site in the tree. Each is Part B's (Task 2 fixes it; the scan stays red until then, so this task's commit keeps the scan `#[ignore]`d with the reason "on until Task 2", and Task 2 removes the `ignore`), or added to the allowlist with its reason, or a new site, added to Part B's table in a ticket comment.
- [ ] Plant one raw comparison in a scratch copy and show the scan fails (ledger); do not commit it.
- [ ] `cargo clippy --all-targets --all-features --locked -- -D warnings`; commit; publish; comment.

### Task 2: The Product's Sites (design Part B; K-3)

- [ ] For each Part B row: change the site; run the module's existing tests by exact name (`--lib repository::local_sync`, `--lib repository::context_retirement`, `--lib repository::cleanup`, `--lib repository::promotion`, `--lib repository::remote::sync`, `--lib repository::remote::state`), which must stay green on Linux, including every retirement refusal test (design Risks).
- [ ] Remove the scan's `ignore`; it passes.
- [ ] Commit; publish; comment with the changed sites.
- [ ] Ask the owner to approve a filtered Windows run of the local-sync and retirement failures (lib `repository::local_sync::` and `repository::context_retirement::`, `cli`'s `local_sync::`, `mutation_replay`'s `local_sync`, `mutation_remote`'s `retirement_`, `cli_remote`'s, `e2e`'s `collaborator::`). Record what passes and what still fails; what fails for another cause goes to Task 7's diagnosis.

### Task 3: Test-Side Paths (design Part D; K-5)

- [ ] E-1 to E-12, one file at a time, each followed by its target's failing tests under run B's setting by exact name.
- [ ] Run B in full (the owner stops the factory): no path failure remains; vh-ve2se's test is Task 8's.
- [ ] Commit; publish; comment.

### Task 4: Line Endings (design Part E; K-6, K-7)

- [ ] `git ls-files --eol > before`; add the `.gitattributes` line; `git add --renormalize .` shows no change; `git ls-files --eol > after`; the `i/` column is identical (ledger).
- [ ] For each of the six run-A tests: reproduce under run A's setting by exact name; state its cause (product or fixture) in a ticket comment; fix it; it passes with and without the setting.
- [ ] Commit; publish; comment.
- [ ] Ask the owner to approve one filtered run on Windows and one on macOS (or `platforms=all` with one filter) for Tasks 3 and 4's counterparts: the `RUNNER~1` and `/var` groups, the document searches, the `drafts` golden files, the setup and closure lifecycles. Record the results.

### Task 5: The Manage Button (design Part F; K-8)

- [ ] Write the long-path test in `repositories_manage_tests.rs`; run it by exact name with `--features desktop`: it fails (the button not visible).
- [ ] Change the row (design R-12); the test passes; the existing `repositories_manage_tests`, `settings_sheet` and `keyboard_tests::settings` tests pass on Linux.
- [ ] The desktop release lint (`cargo clippy --locked --features desktop --bin manyhands -- -D warnings`); commit; publish; comment.

### Task 6: macOS's Single Causes (design Part F's macOS table; K-9)

- [ ] E-13, E-14, E-17, E-18 as the table says; each failing test by exact name on Linux where it runs there (the `secondary-enter` tests do), else by reading.
- [ ] E-15 and E-16: gate or fix per the table, each gate in the ledger's list.
- [ ] Commit; publish; comment.
- [ ] Ask the owner to approve a filtered macOS run of Tasks 5 and 6's tests and every macOS failure left (the inventory's 75 minus those Tasks 2 to 4 fixed). What still fails is diagnosed (R-9) and fixed in this task.

### Task 7: Windows's Single Causes (design Part F's Windows table, Part G; K-10, K-11)

- [ ] The key verbs: the answer's message carries the key store's error kind (R-8); a filtered Windows run of `cli`'s `keys::` shows the cause; fix it in `KeyStore`, or move the tests to `for_home` with the test's home (R-8). If a new result code is needed, stop and ask the owner.
- [ ] E-19: gate the factory's setup tests to Unix.
- [ ] Part G: the Windows-only override; `cargo nextest show-config test-groups --profile regression --all-features --locked` and `cargo nextest list --profile regression --all-features --locked` succeed (U-1: record whether `platform` was accepted).
- [ ] The rows left after Tasks 2 to 4 ("unknown"): from the Task 4 filtered run, diagnose each still failing (R-9), fix it, and test it by exact name on Linux where its cause reproduces there.
- [ ] Commit; publish; comment.
- [ ] Ask the owner to approve a filtered Windows run of every Windows failure left. Repeat diagnosis and fix until none is left but gates.

### Task 8: GitHub's Linux Runners (design Part F's last paragraph; K-12)

- [ ] vh-pb7rv: find whether the descriptors reach the hands sandbox through the factory or through the test's child (U-6); fix the product (close inherited descriptors before a sandbox starts) or the test (E-20, E-21); F-15 3 and 6 diagnosed against the runner's resolver layout. The tests pass locally.
- [ ] E-22, E-23: each waits for what it asserts; each passes locally under run A's full-load conditions (it failed there).
- [ ] Commit; publish; comment.
- [ ] Ask the owner to approve a filtered run on `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` of these tests.

### Task 9: Lints And The Toolchain Condition (design Part H; K-13, K-14)

- [ ] Each lint error of vh-g2tw6 and vh-fq505, gated or fixed (E-24 for test-only code); `cargo clippy --all-targets --all-features --locked -- -D warnings` and the desktop release lint clean on Linux.
- [ ] K-14 in `build.yml` and `regression.yml`; `nix run nixpkgs#actionlint -- .github/workflows/build.yml .github/workflows/regression.yml` clean.
- [ ] Commit; publish; comment.
- [ ] Ask the owner to approve Build `suite=ci`, `platforms=all`. All four green.

### Task 10: AGENTS.md (design Part I)

- [ ] The Testing Strategy lines and the area-table row; commit; publish.

### Task 11: The Evidence Runs (K-15, K-16)

- [ ] Ask the owner to approve Build `suite=regression`, `platforms=all`. Every job green inside its timeout, or a failure handled by the Causes and Gates rules; repeat after fixes with the owner's approval.
- [ ] Runs A and B on Linux at the final SHA (the owner stops the factory): A fails only vh-w0nd1's 24, B none.

### Task 12: Review-Ready, Review And Close

- [ ] Fetch and merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean; the static gates; the local CI tier; the latest CI run green.
- [ ] Review-ready comment: each K-row's evidence, each cause, the gate list for the owner's approval (K-15), the folded tickets' state; ticket status `review`.
- [ ] Independent review of the whole branch; fixes; re-review of the fix diff.
- [ ] After approval: comments on the folded tickets; status `done`; `ticket close` of this ticket, and of each folded ticket (vh-nnt39 stays open for Cycle 06), each after the owner sees its preview.

## Plan Self-Review

| Row or ruling | Task |
| --- | --- |
| K-1 | done (decision 2) |
| K-2, R-1 to R-3 | 1 |
| K-3 | 2 |
| K-4, R-11 | 1, 2 |
| K-5, R-4 | 3 |
| K-6, K-7, R-5, R-9 | 4 |
| K-8, R-12 | 5 |
| K-9, R-6 | 6 |
| K-10, K-11, R-7, R-8 | 7 |
| K-12 | 8 |
| K-13, K-14 | 9 |
| Part I | 10 |
| K-15, K-16, R-10 | 11, 12 |
| Gates | 12 |
