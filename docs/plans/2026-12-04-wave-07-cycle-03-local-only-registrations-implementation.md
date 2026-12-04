---
id: 01M91G3K51TEP8H78KKF22KPPK
title: 'Wave 07 Cycle 03 Implementation Plan: Local-Only Registrations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 03 Implementation Plan: Local-Only Registrations

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give a registration a publication setting that is never committed, register a clone with publication off through `repo enable --local-only`, refuse every command that would reach the publication remote or reserve the remote row with `publication_off` before it writes anything, keep comments local with nothing pending, keep the desktop from polling such a registration, add `context materialize`, and show the setting in `repo inspect` and `repo list`.

**Architecture:** A registry column, `repositories.publication`, read by a small module, `publication.rs`, that also holds the publication gate: a total table over `Command`, checked at the mutation boundary beside the setup gate and again at acceptance (Parts A and B). The library's poll, its eligibility, `host observe`, `operation resume` and a comment's publication refuse or stop on their own for the paths the boundary's table cannot see (Parts B and C). `context materialize` is a new intent through `prepare_context` (Part D). Reads gain the field (Part E); the desktop's scheduler reads `NotPolled` (Part F).

**Tech Stack:** Rust, `rusqlite`, `git2`, `clap` (the CLI catalog), no SSH case.

**Spec:** [Cycle 03 design](2026-12-04-wave-07-cycle-03-local-only-registrations-design.md) (revision 1), under the [Cycle document](../Cycles/wave-07-cycle-03-local-only-registrations.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, not yet independently reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM0JEM7MB1FCV6CQ8P1WB` on `manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session; Cycle 01 builds in another session, so check before a full build). Desktop compile checks run with `--features desktop-test-support --tests`, on their own.

**Registry.** The migration is one-way. Never run this branch's CLI or library against the owner's registry. Any run outside `cargo test` uses an isolated `HOME`, `MANYHANDS_DATA_DIR` and `GIT_CONFIG_GLOBAL` under a temporary root. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <module path>::<test> -- --exact`, or `--test <target> <name> -- --exact`. A test whose golden or fixture the step rewrote counts as changed. Task 0 confirms every module path this plan names, and the ledger records any correction. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Never run an SSH-harness target between steps. This plan adds no SSH case and edits none.
- Each new test sits at the cheapest layer that catches its regression (design Testing): library tests first, then `tests/mutation_contract.rs` for the boundary's goldens, then the `cli` target for the journey.
- The fast tier and the SSH tier run once, in Task 10; after a fix wave, only the targets whose code or tests changed run again.
- No real waits: no test sleeps.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger with the stub's description. A table test's rows are each shown red, by one run per stub where one stub cannot fail them all. Rows that pin unchanged behaviour (an on registration, an enable without the flag) are exempt and recorded as such.

**Test edits.** The design's named edits E-1 to E-15, and the edits Task 0's sweep finds, under the owner's test-edit approval: each logged in the ledger as E-16 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner. A golden rewrite is logged with its diff's summary, and a rewrite that changes more than the fields of design Parts A, C, E and G stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the registration tests: a function is added in the task that first calls it from production code, an enum value's exhaustive matches get arms in the task that adds it, a schema and its pins land with its first golden, a new code lands with a golden that holds it, and a new verb lands with its taxonomy row, its `autonomy.md` cell in both trees and the help goldens.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Tasks 3 and 7 and 10, and whenever main moves; Cycle 01 (vh-9h0d1) may land meanwhile, and its merge is resolved by keeping both sides' calls, rows and counts. Never rebase.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 10, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-fz92n after Tasks 0, 3, 5, 7 and 9, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs, the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM0JEM7MB1FCV6CQ8P1WB --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **No command reaches the remote from an off registration.** A command left in `Carries` that publishes, fetches, observes a host or reserves the remote row is the worst defect here. P2 pins the table, P3 runs every Refused command, and Task 0 reads every `Carries` command's path for a remote call (Task 3 Step 1).
- **An ordinary registration is untouched.** Every existing test passes unedited except E-1 to E-15; the enable's digest without the flag is byte-stable (Task 2 Step 1, the digest row); `invalid_remote` without the flag is unchanged (the `mutation_confirmation` tests, Task 2 Step 4).
- **A refused command writes nothing**, including the poll's attempt, the eligibility's clamp, the setup completion and a request record. P3 and P6 compare the tables before and after.
- **A materialized item is a working item.** After `context materialize`, `ticket show`, `ticket save` and `comment add` work on an item the primary does not hold. P7's first rows and P9 pin it.
- **The two settings cannot be mixed.** An enable with the other setting writes nothing, in the binding and under the lease. P4's rows pin it.

---

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger | — |
| 1 | `src/repository/publication.rs` (new: `Publication`, `of`), `publication_tests.rs` (new), `src/repository.rs` (the module, `registration_publication`, `reconcile_registration`'s parameter and its callers), `src/repository/discovery.rs` (`migrate_repository_publication`, its call, its test); E-1 | 0 |
| 2 | `mutation/bind/repo.rs` (`RepoEnableInput.local_only`, `From`, `fields`, `observe_repository`, `state_digest`, `check`, `route_of`, `end_state_holds`, `registers_only`, `preview`), `bind/repo_tests.rs`, `src/repository.rs` (`enable_direct_with`, `enable_with_identity_provider`, `enable_recorded`, `RepositoryErrorKind::PublicationSettingDiffers`), `mutation/outcome.rs` (its mapping), `mutation/dto.rs` (`RepositoryPreviewDto.publication`), `schemas/v1/preview.schema.json`, `src/bin/manyhands-cli/catalog.rs`, `admin.rs`, `desktop/services/requests/build.rs`; E-3, E-4 (the flag), E-6 (the preview's enum), E-14 (`RepoEnableInput`) | 1 |
| 3 | `src/results.rs`, `src/results_tests.rs`, `mutation/outcome.rs` (`recovery`), `schemas/v1/envelope.schema.json`, `request.schema.json`, `mutation/command.rs` (`PublicationGate`, `publication_gate`, its test), `publication.rs` (`check`, `admit`), `mutation/execute.rs`, `mutation/confirm.rs`, `tests/mutation_contract.rs` (P3), `tests/support/mutation_golden.rs`, the four `mutation_v1/*_publication_off.json` goldens; E-5, E-6 (the code enums), E-12 (the four) | 2 |
| 4 | `remote/poll.rs` (`RemotePollError::PublicationOff`, `PollIneligibility::PublicationOff`, `poll_publication_remote`, `automatic_poll_eligibility`, `Display`), `remote/history.rs`, `remote/poll_tests.rs`, `mutation/bind/poll.rs` (`stopped`), `mutation/bind/host.rs` (`observe_host`), `mutation/bind/resume.rs` (`prepare`), `desktop/services/mod.rs` (`Backend::publication`), `desktop/services/scheduler/registration.rs`, `desktop/services/poll_convert.rs`, their tests | 3 |
| 5 | `comment_publication.rs` (`CommentPublicationState::NotRequested`, `synchronize_comment_receipt`, `retry_comment_publication_with`), `comment_publication_tests.rs`, `mutation/bind/comment.rs` (`saved`, the resume mapping, `recorded_effects`), `mutation/dto.rs` (`CommentMutationDto`'s doc), `schemas/v1/comment_mutation.schema.json`; E-6 (the comment's enum), E-15 | 4 |
| 6 | `read/dto.rs`, `read/admin.rs` (`list_repositories`, `inspect_selected`), `schemas/v1/repository_summary.schema.json`, `repository_inspection.schema.json`, `src/bin/manyhands-cli/human.rs`, `human_tests.rs`, the four read goldens; E-2, E-6 (the two enums), E-14 (the DTO literals) | 5 |
| 7 | `src/repository.rs` (`ContextIntent::Materialize`, `prepare_context`, `prepare_context_unlocked`, `refuse_closed_ticket`), `remote/poll.rs` and `remote/state.rs` (visibility), `src/repository/context_materialize_tests.rs` (new), `mutation/command.rs` (every table), `mutation/mod.rs`, `mutation/bind/context.rs` (`ContextMaterializeInput`, `ContextMaterializeBinding`), `mutation/dto.rs` (`from_stored`), `bind/mod.rs` (`recorded_effects`), `src/bin/manyhands-cli/catalog.rs`, `catalog_tests.rs`, `dispatch.rs`, `retirement.rs`, `tests/support/conformance.rs`, the conformance row's target, `tests/cli/inventory.rs`, `tests/cli/skills.rs`, `help_root.json`, `help_root_text.txt`, `tests/mutation_contract.rs` (P10), `mutation_v1/context_materialize.json`, `docs/RFC/cli-contract.md` (the taxonomy row only), `skills/manyhands-overview/references/autonomy.md` and `.agents/skills/…` (the cell); E-4 (the verb), E-7 to E-12 | 6 |
| 8 | `tests/cli/local_only.rs` (new), `tests/cli.rs` (its `mod` list) | 7 |
| 9 | `docs/RFC/cli-contract.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`, `docs/RFC/mvp-rfc.md`, `docs/RFC/repository-index-persistence-and-refresh.md`, `docs/research/wave-03-api-audit.md`, `skills/`, `.agents/skills/`, `tests/cli/exits.rs`, `collaboration_exits.rs`, `recovery_tables.rs`; E-13 | 8 |
| 10 | — | 9 |

## Task 0: Baseline, References, Ledger

**Files:** create the ledger `docs/plans/2026-12-04-wave-07-cycle-03-local-only-registrations-execution.md`.

- [ ] **Step 1:** In the worktree, `git fetch origin`, `git merge origin/main`, `git merge-base --is-ancestor origin/main HEAD`, `git status --short`. Record the base SHA and `HEAD` before and after in the ledger.
- [ ] **Step 2:** Re-check every name, path and line of design Baseline Facts 1 to 22 and Parts A to G at the new `HEAD`, in a ledger table with its current file and line. A name that changed shape stops for the owner.
- [ ] **Step 3:** Confirm every module path this plan names (among them `repository::discovery`'s tests, `repository::publication`'s tests, `repository::mutation::command`'s tests, `repository::mutation::bind::repo`'s tests, `repository::comment_publication_tests`, `repository::remote::poll`'s tests, the new `repository::context_materialize_tests`, the desktop's `scheduler` and `poll_convert` tests, the CLI's `human_tests`), and the targets `repository_enablement`, `mutation_contract`, `mutation_confirmation`, `read_contract`, `cli`. Record corrections.
- [ ] **Step 4: Command sweep (U-3).** For each of the 13 tables of design Baseline Fact 9 and every test that lists commands (E-7), write `ContextPrepare`'s value and one line on whether it fits `ContextMaterialize`. A misfit stops for the owner.
- [ ] **Step 5: Match sweep (U-2, U-5).** List every exhaustive `match` on `RepositoryErrorKind`, `ContextIntent`, `CommentPublicationState`, `PollIneligibility` and `RemotePollError`, desktop and tests included.
- [ ] **Step 6: Count sweep (U-6, U-7).** Read `tests/cli/recovery_tables.rs` `FAMILIES` and the audit's C2, C4 and C5 sections; write, for each verb of design Part B item 1 and `host observe`, its family, its audit Cycle and the counts that change when `publication_off` joins it; and `context cleanup`'s availability label, `DESIGN` row and help goldens, to copy for `context materialize`. Log the edits as E-16 onwards.
- [ ] **Step 7: The `Carries` read.** For each `Carries` command, note in one line whether its path can reach `transport/`, `remote/reservation.rs` or `state::insert_operation*`. Any that can stops for the owner.
- [ ] **Step 8:** Confirm that no CI test list changes: this Cycle adds no test target (`tests/cli/local_only.rs` is a module of `cli`).
- [ ] **Step 9:** Commit the ledger. The orchestrator pushes the branch and adds the start checkpoint comment.

## Task 1: The Setting (Design Part A Items 1 To 3, R-2)

**Files:** `src/repository/publication.rs` (new), `src/repository/publication_tests.rs` (new), `src/repository.rs`, `src/repository/discovery.rs`, `tests/repository_enablement.rs`. Named edit: E-1.

**Interfaces:** Produces `pub enum Publication { On, Off }` with `pub fn as_str(self) -> &'static str` (`"on"`, `"off"`) and `Serialize` as that string; `pub(crate) fn of(connection: &rusqlite::Connection, root: &str) -> rusqlite::Result<Option<Publication>>`; `RepositoryService::registration_publication(&self, root: &Path) -> Result<Option<Publication>, ReadError>`; `reconcile_registration(…, publication: Publication)` (its `INSERT` only).

- [ ] **Step 1: Write the failing tests.** `discovery.rs` `repository_publication_migration_adds_the_column_once`: a registry built with `repositories` lacking the column (copy `registry_without_pull_request_mode`'s approach) and one row gains `publication`, the row reads `'on'`, a second `migrate_registry` leaves the column list unchanged, and `INSERT … publication = 'maybe'` fails the CHECK. `publication_tests.rs` `of_reads_on_off_and_unregistered`: three rows. E-1's column.
- [ ] **Step 2: Run** each:
  `devenv shell -- cargo test --all-features --locked --lib repository::discovery::tests::repository_publication_migration_adds_the_column_once -- --exact`
  `devenv shell -- cargo test --all-features --locked --lib repository::publication::tests::of_reads_on_off_and_unregistered -- --exact`
  `devenv shell -- cargo test --all-features --locked --test repository_enablement registry_creates_repository_and_discovery_metadata_schema -- --exact`
  Expected: FAIL.
- [ ] **Step 3: Implement** the module, `migrate_repository_publication` called last in `migrate_registry`, `registration_publication`, and `reconcile_registration`'s parameter, every existing caller passing `Publication::On`.
- [ ] **Step 4: Run** the three again. Expected: PASS.
- [ ] **Step 5: Commit** "repository: the registration's publication setting".

## Task 2: `repo enable --local-only` (Design Part A Items 4 To 9, R-3 To R-5)

**Files:** see the File Map. Named edits: E-3, E-4 (the flag), E-6 (the preview's enum), E-14 (`RepoEnableInput`).

**Interfaces:** Consumes Task 1's `Publication`, `of`, `reconcile_registration`. Produces `RepoEnableInput.local_only: bool`; `enable_direct_with(…, publication: Publication)`; `RepositoryErrorKind::PublicationSettingDiffers` → `invalid_input`; `RepositoryPreviewDto.publication: Publication`.

- [ ] **Step 1: Write the failing test** `bind/repo_tests.rs` `repo_enable_local_only`, a table through `service.execute` with `local_only: true` unless the row says otherwise, each row's expected code and, where it registers, the stored setting:
  - a clone whose configuration names no remote → `ok`, `off`;
  - names `origin`, absent → `ok`, `off`;
  - names `origin` with an `https://` URL → `ok`, `off`;
  - no configuration → `ok` with the "Initialize Manyhands" commit, `off`;
  - no configuration, `integration: pull_request` → `invalid_input`, nothing written;
  - no configuration, a remote and a forge whose default is pull requests → `invalid_input`, nothing written;
  - a configured pull-request clone → `ok`, `off`;
  - registered `off`, flag set → `already_applied`; flag unset → `invalid_input`;
  - registered `on`, flag set → `invalid_input`; flag unset → `already_applied` (unchanged behaviour, exempt from red);
  - the request digest of an enable without the flag equals the digest computed before this Cycle (record the expected digest from the unchanged code in Step 2's red run, as a literal).
  And `--prepare` with the flag shows `publication: "off"`.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --lib repository::mutation::bind::repo::tests::repo_enable_local_only -- --exact`. Expected: FAIL (no field), then FAIL on behaviour.
- [ ] **Step 3: Implement** design Part A items 4 to 9: the field (E-14's literals get `local_only: false`), `fields`, the observation (`registered: Option<Publication>`), `state_digest`, `check`, `route_of`, `end_state_holds`, `registers_only`, the domain's parameter and re-check, the error kind and its mapping, the preview field and schema (E-3, E-6), the catalog option and `admin.rs` (E-4's `--local-only`), `build.rs`.
- [ ] **Step 4: Run** Step 2's test, then `devenv shell -- cargo test --all-features --locked --test mutation_confirmation a_registration_whose_publication_remote_is_missing_is_refused_at_its_preview -- --exact` and `--test mutation_confirmation a_registered_repository_whose_publication_remote_is_missing_is_refused_at_its_preview -- --exact` (both unchanged), `--test cli repository::enable_an_existing_repository -- --exact` (E-3's golden; Task 0 confirms the path), and `--test cli help::root_help_and_bare_call_match_in_both_modes_without_data -- --exact`, `help::human_help_is_identical_at_small_and_large_columns_and_matches_root_golden -- --exact` and `help::resource_and_command_help_have_scoped_goldens_without_data -- --exact` (E-4). Expected: PASS.
- [ ] **Step 5: Commit** "repo enable: --local-only registers with publication off".

## Task 3: The Code And The Gate (Design Part B Items 1 To 4, Part G Items 1 And 3, R-6 To R-8, R-21, R-22)

**Files:** see the File Map. Named edits: E-5, E-6 (the code enums), E-12 (the four goldens).

**Interfaces:** Produces `ResultCode::PublicationOff` (`"publication_off"`, blocked); `pub(crate) enum PublicationGate { Refused, Carries }`; `Command::publication_gate(self) -> PublicationGate`; `publication::check(service: &RepositoryService, command: Command, root: &Path) -> Result<(), Answer>`; `publication::admit(tx: &rusqlite::Transaction, command: Command, place: Place<'_>) -> Result<(), ReadError>`.

- [ ] **Step 1: Write the failing tests.** `command.rs` `every_command_has_the_publication_gate_of_the_design` (P2): the Refused names of design Part B item 1 and every other name as Carries, each command once, `seen.len() == Command::ALL.len()`. `tests/mutation_contract.rs` `the_publication_gate_refuses_before_any_write` (P3): an off registration (made with Task 2's enable) whose configuration names `origin`, absent; for each Refused command, a `Mutation` with valid IDs, executed and, when `needs_confirmation`, prepared: code `publication_off`, failure class blocked, empty `recovery`, and `request_records`, the remote tables, `operation_records` and the lifecycle tables equal before and after; the same rows in an on registration answer anything but `publication_off`. It writes `mutation_v1/remote_select_publication_off.json`, `item_sync_publication_off.json`, `ticket_close_publication_off.json` and `poll_once_publication_off.json` (Task 0 Step 6 may change which verbs hold them). E-5.
- [ ] **Step 2: Run**
  `devenv shell -- cargo test --all-features --locked --lib repository::mutation::command::tests::every_command_has_the_publication_gate_of_the_design -- --exact`
  `devenv shell -- cargo test --all-features --locked --test mutation_contract the_publication_gate_refuses_before_any_write -- --exact`
  `devenv shell -- cargo test --all-features --locked --lib results::tests::result_codes_match_the_design_table_exactly -- --exact`
  Expected: FAIL.
- [ ] **Step 3: Implement** the code (macro, `recovery` arm, both schema enums), the table, `check` and `admit`, and their calls in `first_call`, the prepare path and the two acceptance sites; and, if P3's `conflict resolve` row answers before the gate (design U-9), `check` in `bind/conflict.rs` `settle_target` before it writes. Add the four goldens to `CASES` with `MANYHANDS_UPDATE_GOLDEN=1` on P3 alone.
- [ ] **Step 4: Run** Step 2's three, then `--lib results::tests::result_code_messages_are_fixed -- --exact`, `--test read_contract published_enumerations_list_exactly_the_registered_values -- --exact`, and `--test mutation_contract` the two code-coverage tests by exact name (Task 0 confirms them). Show P3 red against a stub `check` that returns `Ok(())`, recorded. Expected: PASS.
- [ ] **Step 5: Commit** "mutation: the publication gate and publication_off".

## Task 4: The Paths The Table Cannot See (Design Part B Items 5 To 8, Part F, R-9 To R-12)

**Files:** see the File Map.

**Interfaces:** Consumes Task 1's `registration_publication` and Task 3's code. Produces `RemotePollError::PublicationOff`, `PollIneligibility::PublicationOff`, `Backend::publication(&self, root: &Path) -> Option<Publication>` (default method).

- [ ] **Step 1: Write the failing tests.** `remote/poll_tests.rs` `an_off_registration_is_never_polled` (P6): explicit and automatic `poll_publication_remote` answer `RemotePollError::PublicationOff`, and `automatic_poll_eligibility` answers `NotEligible { reason: PublicationOff, next_eligible_at: None }`, each with `remote_polling_state` and every remote table equal before and after. P3 gains two rows: `operation resume` of a comment made in the off registration, and `host observe` through `observe_host`, each `publication_off`. The desktop's `scheduler/registration.rs` tests gain `an_off_registration_is_not_polled`: a backend whose `publication` answers `Some(Off)` reads `Read::NotPolled` without reading the remotes.
- [ ] **Step 2: Run** each by exact name (`--lib repository::remote::poll::tests::an_off_registration_is_never_polled`, `--test mutation_contract the_publication_gate_refuses_before_any_write`, and the desktop test with `--features desktop-test-support` on its own). Expected: FAIL.
- [ ] **Step 3: Implement** design Part B items 5 to 8 and Part F, with every arm Task 0 Step 5 listed.
- [ ] **Step 4: Run** Step 2's tests. Expected: PASS. Show P6 red against a stub that checks after `poll_probed`, recorded.
- [ ] **Step 5: Commit** "poll, host observe, resume: refuse an off registration".

## Task 5: Local Comments (Design Part C, R-13)

**Files:** see the File Map. Named edits: E-6 (the comment's enum), E-15.

**Interfaces:** Produces `CommentPublicationState::NotRequested`.

- [ ] **Step 1: Write the failing test** `comment_publication_tests.rs` `a_comment_in_an_off_registration_is_not_requested` (P5): in an off registration whose configuration names an absent `origin`, the boundary's `comment add` answers `ok`, `effects.publication` `not_requested`, `data.publication` `not_requested`, `pending_reason` null; `remote_operation_records` has no row; `list_operations` is empty; the same request again answers the same; a rebuilt answer (`recorded_effects`) says `not_requested`. Task 4's P3 resume row now reaches the library's own `NotRequested` too.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --lib repository::comment_publication_tests::a_comment_in_an_off_registration_is_not_requested -- --exact`. Expected: FAIL.
- [ ] **Step 3: Implement** design Part C, the schema value and its pin (E-6), and E-15's arms.
- [ ] **Step 4: Run** Step 2's test and `--test read_contract published_enumerations_list_exactly_the_registered_values -- --exact`. Expected: PASS.
- [ ] **Step 5: Commit** "comments: nothing pending with publication off".

## Task 6: Reads (Design Part E, R-20)

**Files:** see the File Map. Named edits: E-2, E-6 (the two enums), E-14 (the DTO literals).

- [ ] **Step 1: Write the failing tests.** `human_tests.rs` `an_off_registration_says_so`: a list line ending `  publication=off` and an inspection with a `Publication: off` line; an on registration's lines unchanged (exempt). `tests/read_repository.rs` (Task 0 confirms the target) `repo_inspect_and_list_give_the_publication`: on, off, and an unregistered root (`null`).
- [ ] **Step 2: Run** each by exact name, and the four golden tests of E-2 (`--test read_contract repo_list_matches_its_schema_and_golden`, `repo_inspect_matches_its_schema_and_golden`; `--test cli admin::repo_list`, `admin::repo_inspect`, names confirmed by Task 0). Expected: FAIL.
- [ ] **Step 3: Implement** design Part E; rewrite the four goldens with `MANYHANDS_UPDATE_GOLDEN=1` on their tests alone and check that each diff is the one field.
- [ ] **Step 4: Run** Step 2's tests. Expected: PASS.
- [ ] **Step 5: Commit** "repo inspect, repo list: the publication setting".

## Task 7: `context materialize` (Design Part D, Part G Item 2, R-14 To R-19)

**Files:** see the File Map. Named edits: E-4 (the verb), E-7 to E-12.

**Interfaces:** Produces `ContextIntent::Materialize`; `ContextMaterializeInput { pub root: PathBuf, pub id: ItemId }`; `Mutation::ContextMaterialize`; `Command::ContextMaterialize`.

- [ ] **Step 1: Write the failing tests.** `context_materialize_tests.rs` `materialize_from_a_local_branch` (P7), every row of design Testing's P7 with its expected outcome or code (the existing refusals' codes from U-4, recorded), and for each refusal: no worktree, the branch at its tip, no new row. `tests/mutation_contract.rs` `context_materialize_answers` (P10): `ok` with `created: true`, then `already_applied` with `created: false`, writing `mutation_v1/context_materialize.json`.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --lib repository::context_materialize_tests::materialize_from_a_local_branch -- --exact` and `--test mutation_contract context_materialize_answers -- --exact`. Expected: FAIL.
- [ ] **Step 3: Implement** the intent in the domain, the visibility widening, the command in every table (Task 0 Step 4's values), the binding, `from_stored` and `recorded_effects`, the CLI entry, dispatch and `retirement.rs` `materialize`, the taxonomy row, the `autonomy.md` cell in both trees, and E-7 to E-12.
- [ ] **Step 4: Run** Step 2's tests, then by exact name: the `command.rs` tests E-7 touched, the conformance test of E-8's row, `--test cli inventory::` each test E-9 touched, `--bin manyhands-cli catalog_tests::` the `DESIGN` test, `--test cli skills::every_mutation_sits_in_one_autonomy_column`, and the help tests of E-4. Show P7 red against a stub intent that behaves as `Create` (the "no branch", "nonconforming", "unfinished record" and "closed ticket" rows fail), recorded. Expected: PASS.
- [ ] **Step 5: Commit** "context materialize: a worktree from an existing local branch".

## Task 8: The Journey (Design P9; Acceptance A1)

**Files:** `tests/cli/local_only.rs` (new), the `cli` target's module list.

- [ ] **Step 1: Write the test** `the_local_only_journey` (P9), every step of design Testing's P9, using `tests/cli/repository.rs`'s `Fixture` pattern and `commit_tracked_configuration` for `publication_remote = "origin"`, and `tests/cli/collaboration.rs`'s `SELECT COUNT(*)` reads of the registry. The ticket branch to materialize is made with `git2` in the clone, from a commit that adds a conforming ticket.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --test cli local_only::the_local_only_journey -- --exact`. Expected: PASS. Show it red once by running it against Task 7's tree with Task 3's `check` stubbed to `Ok(())` (the Refused verbs fail), recorded.
- [ ] **Step 3: Commit** "cli: the local-only journey".

## Task 9: The Contracts, RFCs, Audit And Skills (Design D-1 To D-5, Part G Item 3)

**Files:** see the File Map. Named edit: E-13.

- [ ] **Step 1:** Write D-1 to D-5. In the CLI contract, the recovery rows follow Task 0 Step 6's family list and name Task 3's goldens; the audit gains `publication_off` in each verb's code set; both skill trees get the same text.
- [ ] **Step 2: Run** by exact name: `--test cli recovery_tables::` each of its tests, `--test cli exits::` the audit-count tests, `--test cli collaboration_exits::` the C4 and C5 count tests, `--test cli authoring_exits::` its count test if Task 0 found one touched, `--test cli skills::` each of its tests, `--test cli inventory::` the taxonomy test. Expected: FAIL until E-13's counts are applied; then PASS.
- [ ] **Step 3:** Diff `skills/` against `.agents/skills/` for the files touched and confirm the new text is the same in both.
- [ ] **Step 4: Commit** "docs: publication off in the contracts, the audit and the skills".

## Task 10: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved. Then `git merge-tree --write-tree HEAD origin/main`. Expected: no conflicts.
- [ ] **Step 2:** The static gates. Expected: clean.
- [ ] **Step 3: The fast tier**, AGENTS.md's command as written, with `--no-fail-fast`. Expected: PASS, apart from the known desktop-scheduler load flakes, each then passed alone. Record the time.
- [ ] **Step 4: The SSH tier**, derived from `git diff --name-only origin/main...HEAD` against AGENTS.md's table; at planning `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `remote_polling`, `cli_remote` (for `src/repository/remote/`), `mutation_remote` (for `src/repository/mutation/`) and `comment_publication` (for `src/repository/comment_publication*`). Each runs once as `devenv shell -- cargo test --all-features --locked --test <target>`. Expected: PASS. Record the times.
- [ ] **Step 5: Final review.** A fresh reviewer (the most capable model) reviews the whole branch against the design; a fix wave follows if needed, and after it only the targets whose code or tests changed run again.
- [ ] **Step 6:** Update the Cycle document's Acceptance statuses (through `manyhands-documents`) and the ledger. The orchestrator adds the review-ready comment (gates, tiers and times, the named edits applied) and pushes the branch.
- [ ] **Step 7: After review approval only:** commit any owned edit to the ticket's `ticket.md`, save the status as done with `ticket save`, publish with `item sync`, then run `ticket close --prepare` from the main checkout with the key loaded in ssh-agent, show the owner what will merge, publish and be removed, and `--confirm` after the owner's go-ahead. The close performs the merge. Then, through `manyhands-documents` and with the owner's go-ahead for each save and promotion (D-6): tick Cycle 03's boxes in the Wave 07 document; update vh-0tcrp with what is left of it; set this Cycle's three documents' status to done; promote the three. Leave the Cycle document's notes on vh-eqzn3, vh-pwd36 and vh-0tcrp if not yet left. Native CI runs after the merge, on main, only when the owner dispatches it.

## Plan Self-Review

| Acceptance or ruling | Task |
| --- | --- |
| A1 | 8 |
| A2 | 3, 4 |
| A3 | 2 |
| A4 | 1 |
| A5 | 5 |
| A6 | 4 |
| A7 | 7, 8 |
| A8 | 6 |
| A9 | 3, 7 |
| A10 | 9 |
| A11 | 10 |
| R-1 | 9 |
| R-2 | 1 |
| R-3, R-4, R-5 | 2 |
| R-6, R-7, R-8, R-21, R-22 | 3 |
| R-9, R-10, R-11, R-12 | 4 |
| R-13 | 5 |
| R-20 | 6 |
| R-14, R-15, R-16, R-17, R-18, R-19 | 7 |
| E-1 | 1 |
| E-3, E-14 (`RepoEnableInput`) | 2 |
| E-4 | 2 (the flag), 7 (the verb) |
| E-5 | 3 |
| E-6 | 2, 3, 5, 6 |
| E-2, E-14 (the DTOs) | 6 |
| E-7 to E-11 | 7 |
| E-12 | 3, 7 |
| E-13 | 9 |
| E-15 | 5 |
| U-1 | 2 |
| U-2, U-3, U-5, U-6, U-7 | 0 |
| U-4, U-8 | 7 |
| U-9 | 3 |
