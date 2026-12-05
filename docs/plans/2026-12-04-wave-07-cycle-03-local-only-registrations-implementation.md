---
id: 01M91G3K51TEP8H78KKF22KPPK
title: 'Wave 07 Cycle 03 Implementation Plan: Local-Only Registrations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 03 Implementation Plan: Local-Only Registrations

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give a registration a publication setting that is never committed, register a clone with publication off through `repo enable --local-only`, refuse every command that would reach the publication remote or reserve the remote row with `publication_off` before it writes anything, keep comments local with nothing pending, keep the desktop from polling such a registration, add `context materialize`, and show the setting in `repo inspect` and `repo list`.

**Architecture:** A registry column, `repositories.publication`, read by a small module, `publication.rs`; a publication gate in `mutation/publication_gate.rs`, a total table over `Command` checked at the mutation boundary beside the setup gate and again at acceptance (Parts A and B). The library's poll, its eligibility, `host observe`, `operation resume` and a comment's publication refuse or stop on their own for the paths the boundary's table cannot see (Parts B and C). `context materialize` is a new intent through `prepare_context` (Part D). Reads gain the field (Part E); the desktop's scheduler reads `NotPolled` (Part F).

**Tech Stack:** Rust, `rusqlite`, `git2`, `clap` (the CLI catalog), no SSH case.

**Spec:** [Cycle 03 design](2026-12-04-wave-07-cycle-03-local-only-registrations-design.md) (revision 4), under the [Cycle document](../Cycles/wave-07-cycle-03-local-only-registrations.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved** by the owner on 2026-12-04, at revision 4 (Cycle document decision 11). Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for Task 3's design checkpoint and the final review. Revision 4: the reviews of revisions 1, 2 and 3 applied, with decision 10. Three rounds found blockers in the gate's handling of a changing setting, so Task 3 is test-first with a design checkpoint (design "Design Checkpoint Obligations"); revision 4 is not independently reviewed. Implementation: **done**: the owner approved the review on 2026-12-05, and the ticket was closed and merged on 2026-12-05 at `37b9855e`. The execution ledger `docs/plans/2026-12-04-wave-07-cycle-03-local-only-registrations-execution.md` records each task, the rulings made in execution (0-1 to 12-1) and the named edits added in execution (E-19 to E-22).

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits, authorized implementation and chosen the execution method. Task 0 does not start before that. Met on 2026-12-04 (decision 11).

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM0JEM7MB1FCV6CQ8P1WB` on `manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session; Cycle 01 builds in another session, so check before a full build). Desktop tests run under `--bin manyhands` with `--features desktop-test-support`, on their own.

**Registry.** The migration is one-way. Never run this branch's CLI or library against the owner's registry. Any run outside `cargo test` uses an isolated `HOME`, `MANYHANDS_DATA_DIR` and `GIT_CONFIG_GLOBAL` under a temporary root. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <module path>::<test> -- --exact`, `--bin manyhands <module path>::<test> -- --exact`, or `--test <target> <name> -- --exact`. A test whose golden or fixture the step rewrote counts as changed. Task 0 confirms every module path this plan names, and the ledger records any correction. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a single test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- This plan adds no SSH case. It edits two SSH-harness targets for compilation only (E-14's literal in `tests/mutation_remote.rs`, E-17's arm in `tests/remote_polling.rs`); they are never run between steps, and run in Task 11's SSH tier.
- Each new test sits at the cheapest layer that catches its regression (design Testing): library tests first, then `tests/mutation_contract.rs` for the boundary's goldens, then the `cli` target for the journey.
- The fast tier and the SSH tier run once, in Task 11; after a fix wave, only the targets whose code or tests changed run again.
- No real waits: no test sleeps; clocks are injected.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger with the stub's description. A table test's rows are each shown red, by one run per stub where one stub cannot fail them all. Rows that pin unchanged behaviour (an on registration, an enable without the flag) are exempt and recorded as such.

**Test edits.** The design's named edits E-1, E-2 and E-4 to E-18 (E-3 is withdrawn), and the edits Task 0's sweep finds, under the owner's test-edit approval: each logged in the ledger as E-19 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner. A golden rewrite is logged with its diff's summary, and a rewrite that changes more than the fields of design Parts C, E and G stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the registration tests: a function is added in the task that first calls it from production code, an enum value's exhaustive matches get arms in the task that adds it, a schema and its pins land with its first golden, a new code lands with a golden that holds it, and a new verb lands with its taxonomy row, its `autonomy.md` cell in both trees and the help goldens. One exception: Task 7 binds `Mutation::ContextMaterialize` (with its library golden, so `tests/mutation_contract.rs` `every_bound_command_has_a_golden` stays green) before Task 8 catalogues it, so Task 7's commit leaves `tests/cli/inventory.rs` `every_bound_mutation_is_a_catalogued_mutating_verb_less_the_two_exempt` red, recorded in the ledger, and Task 8's commit makes it green.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Tasks 3, 7 and 11, and whenever main moves; Cycle 01 (vh-9h0d1) may land meanwhile, and its merge is resolved by keeping both sides' calls, rows, codes and counts. Never rebase.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM0JEM7MB1FCV6CQ8P1WB`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 11, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-fz92n after Tasks 0, 3, 5, 8 and 10, at Task 3's design checkpoint (before its code), and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs, the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM0JEM7MB1FCV6CQ8P1WB --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **Nothing reaches the remote from an off registration.** A command left in `Carries`, or a verb or library entry outside the command table (as `remote history` was), that publishes, fetches, observes a host or reserves the remote row is the worst defect here. The design's required outcomes PG1 to PG14 each have a test (Tasks 2 to 5; PG15 is out of scope by statement), P2 pins the table, Task 3 checkpoints the design before code, and Task 0 Step 7 looks for a way in that no row covers.
- **An ordinary registration is untouched.** Every existing test passes unedited except the named edits; the enable's intent and state digests without the flag are unchanged (Task 2's `the_enable_digests_are_unchanged_without_the_flag`); `invalid_remote` without the flag is unchanged (the `mutation_confirmation` tests, Task 2 Step 5); ordinary previews are unchanged (Task 2 Step 5).
- **A refused command writes nothing**, including the poll's attempt, the eligibility's clamp, the setup completion and a request record. P3 and P6 compare the tables before and after (Tasks 3 and 4).
- **A materialized item is a working item, and its request survives loss.** After `context materialize`, `ticket show`, `ticket save` and `comment add` work on an item the primary does not hold; a replay, an interruption and `operation resume` finish it. P7 and P9 pin it (Tasks 7 and 9).
- **The two settings cannot be mixed.** An enable with the other setting writes nothing, in the binding and in the domain. P4's rows and `enable_recorded_refuses_the_other_setting` pin it (Task 2).

---

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger | — |
| 1 | `src/repository/publication.rs` (new: `Publication`, `of`), `publication_tests.rs` (new), `src/repository.rs` (the module and re-export, `registration_publication`, `reconcile_registration`'s parameter and its callers), `src/repository/discovery.rs` (`migrate_repository_publication`, its call, its test); E-1 | 0 |
| 2 | `mutation/bind/repo.rs` (`RepoEnableInput.local_only`, `From`, `fields`, `observe_repository`, `state_digest`, `check`, `route_of`, `end_state_holds`, `registers_only`, `preview`), `bind/repo_tests.rs`, `src/repository.rs` (`enable_direct_with`, `enable_with_identity_provider`, `enable_recorded` at both `reconcile_registration` sites, `RepositoryErrorKind::PublicationSettingDiffers`), `mutation/outcome.rs` (its mapping), `mutation/dto.rs` (`RepositoryPreviewDto.publication`), `schemas/v1/preview.schema.json`, `src/bin/manyhands-cli/catalog.rs`, `admin.rs`, `human_admin.rs` (the optional line), `desktop/services/requests/build.rs`, `setup/enable.rs` (`enable_with_setup`'s re-check); E-4 (the flag), E-6 (the preview's enum), E-14 (`RepoEnableInput`, `RepositoryPreviewDto`) | 1 |
| 3 | `src/results.rs`, `src/results_tests.rs`, `mutation/outcome.rs` (`recovery`), `schemas/v1/envelope.schema.json`, `request.schema.json`, `mutation/command.rs` (`PublicationGate`, `publication_gate`, its test), `mutation/publication_gate.rs` (new: `check`, `admit`, tests), `mutation/execute.rs`, `mutation/confirm.rs`, `tests/mutation_contract.rs` (P3), `tests/support/mutation_golden.rs`, the four `mutation_v1/*_publication_off.json` goldens; E-5, E-6 (the code enums), E-12 (the four) | 2 |
| 4 | `remote/poll.rs` (`RemotePollError::PublicationOff`, `PollIneligibility::PublicationOff`, `poll_probed`, `automatic_poll_eligibility_at`, `Display`), `remote/history.rs`, `remote/poll_tests.rs`, `tests/remote_polling.rs` (E-17's arm), `mutation/bind/poll.rs` (`stopped`), `mutation/bind/host.rs` (`observe_host`), `desktop/services/mod.rs` (`Backend::publication`), `desktop/services/scheduler/registration.rs` and its tests, `desktop/services/scheduler_consent_tests.rs` (E-18), `desktop/services/poll_convert.rs` and its tests; E-16, E-17, E-18 | 3 |
| 5 | `comment_publication.rs` (`CommentPublicationState::NotRequested`, `synchronize_comment_receipt`, `retry_comment_publication_with`), `comment_publication_tests.rs`, `mutation/bind/comment.rs` (`saved`, the resume mapping, `recorded_effects`), `mutation/bind/resume.rs` (`prepare`), `mutation/dto.rs` (`CommentMutationDto`'s doc), `schemas/v1/comment_mutation.schema.json`, `tests/mutation_contract.rs` (P3's resume row); E-6 (the comment's enum), E-15 | 4 |
| 6 | `read/dto.rs`, `read/admin.rs` (`list_repositories`, `inspect_selected`), `schemas/v1/repository_summary.schema.json`, `repository_inspection.schema.json`, `src/bin/manyhands-cli/human.rs` and its tests, `tests/read_repository.rs`, the four read goldens; E-2, E-6 (the two enums), E-14 (the DTO literals) | 5 |
| 7 | `src/repository.rs` (`ContextIntent::Materialize`, `prepare_context`, `prepare_context_unlocked`, `refuse_closed_ticket`, the retirement hold), `remote/mod.rs`, `remote/poll.rs`, `remote/state.rs` (re-exports and visibility), `src/repository/context_materialize_tests.rs` (new), `mutation/command.rs` (every table), `mutation/mod.rs` (`Mutation::ContextMaterialize`), `mutation/bind/context.rs` (`ContextMaterializeInput`, `ContextMaterializeBinding`), `mutation/dto.rs` (`from_stored`), `bind/mod.rs` (`recorded_effects`), `tests/support/conformance.rs` and the conformance row's target, `tests/mutation_contract.rs` (P10), `mutation_v1/context_materialize.json`, `tests/support/mutation_golden.rs`; E-7, E-8, E-12 (`context_materialize`) | 6 |
| 8 | `src/bin/manyhands-cli/catalog.rs` and its tests, `dispatch.rs`, `retirement.rs`, `tests/cli/inventory.rs`, `tests/cli/skills.rs`, `help_root.json`, `help_root_text.txt`, any scoped help golden of E-4, `docs/RFC/cli-contract.md` (the taxonomy row only), `skills/manyhands-overview/references/autonomy.md` and `.agents/skills/…` (the cell); E-4 (the verb), E-9 to E-11 | 7 |
| 9 | `tests/cli/local_only.rs` (new), `tests/cli.rs` (its `mod` list) | 8 |
| 10 | `docs/RFC/cli-contract.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`, `docs/RFC/mvp-rfc.md`, `docs/RFC/repository-index-persistence-and-refresh.md`, `docs/RFC/application-runtime-and-polling.md`, `docs/research/wave-03-api-audit.md`, `skills/`, `.agents/skills/`, `tests/cli/exits.rs`, `collaboration_exits.rs`, `recovery_tables.rs`; E-13 | 9 |
| 11 | — | 10 |

## Task 0: Baseline, References, Ledger

**Files:** create the ledger `docs/plans/2026-12-04-wave-07-cycle-03-local-only-registrations-execution.md`.

- [ ] **Step 1:** In the worktree, `git fetch origin`, `git merge origin/main`, `git merge-base --is-ancestor origin/main HEAD`, `git status --short`. Record the base SHA and `HEAD` before and after in the ledger.
- [ ] **Step 2:** Re-check every name, path and line of design Baseline Facts 1 to 23 and Parts A to G at the new `HEAD`, in a ledger table with its current file and line. A name that changed shape stops for the owner.
- [ ] **Step 3:** Confirm every module path and test name this plan names, among them: `repository::discovery`'s tests, `repository::publication`'s tests, `repository::mutation::command`'s tests, `repository::mutation::publication_gate`'s tests, `repository::mutation::bind::repo::tests`, `repository::comment_publication_tests`, `repository::remote::poll`'s tests, the new `repository::context_materialize_tests`, the desktop's `scheduler::registration` tests under `--bin manyhands`, the CLI's `human::tests` and `catalog::tests` under `--bin manyhands-cli`; the two code-coverage tests of `tests/mutation_contract.rs` (about 1900, 1914); the four golden tests of E-2 (`read_contract` `repo_list_matches_its_schema_and_golden` and `repo_inspect_matches_its_schema_and_golden`, `cli` `admin::repo_list` and `admin::repo_inspect`); `cli` `repository::enable_an_existing_repository` and the `repo create` prepare tests (about 187, 324); `mutation_contract`'s preview golden tests (about 952, 1053); and the targets `repository_enablement`, `mutation_contract`, `mutation_confirmation`, `read_contract`, `read_repository`, `cli`. Record corrections.
- [ ] **Step 4: Command sweep (U-3).** For each of the ten `command.rs` tables and the five outside it (design Baseline Fact 9), `HOMES`, and every test that lists commands (E-7), write `ContextPrepare`'s value and one line on whether it fits `ContextMaterialize`. A misfit stops for the owner.
- [ ] **Step 5: Match sweep (U-2, U-5).** List every exhaustive `match` on `RepositoryErrorKind`, `ContextIntent` (at least `src/repository.rs` about 304, 2989-3020, 3420-3491 and `bind/ticket.rs` about 334-369, 389, 768-788), `CommentPublicationState`, `PollIneligibility` and `RemotePollError`, desktop and tests included.
- [ ] **Step 6: Count sweep (U-6, U-7, U-10).** Read `tests/cli/recovery_tables.rs` `FAMILIES` and the audit's C2, C4 and C5 sections; confirm the family of each verb of design Part G item 3's four rows, its audit Cycle, and the counts that change when `publication_off` joins it; read `context cleanup`'s availability label, `DESIGN` row and help goldens, to copy for `context materialize`; name the reader of an unfinished context retirement and check whether retirement rows survive `repo remove` and attach to a reused id (U-10; a stale row that would hold an item for good stops for the owner); confirm that an off registration can hold no setup record (PG14). Log the edits as E-19 onwards.
- [ ] **Step 7: The ways in.** For each Carries command, and for every function outside the command table that a front end calls and that can reach `transport/`, `remote/reservation.rs`, `state::insert_operation*` or `state::configure` (at planning: `observe_host`, `remote_history`, `poll_publication_remote`, `poll_publication_remote_observed`, `poll_original_retirement`, the desktop's `poll_setup`, the key and host verbs, and PG15's list), note in one line which row of the design's PG1 to PG15 covers it. Any that no row covers stops for the owner.
- [ ] **Step 8:** Confirm that no CI test list changes: this Cycle adds no test target (`tests/cli/local_only.rs` is a module of `cli`).
- [ ] **Step 9:** Commit the ledger. The orchestrator pushes the branch and adds the start checkpoint comment.

## Task 1: The Setting (Design Part A Items 1 To 3, R-2)

**Files:** see the File Map. Named edit: E-1.

**Interfaces:** Produces `pub enum Publication { On, Off }` with `pub fn as_str(self) -> &'static str` (`"on"`, `"off"`) and `Serialize` as that string, re-exported from `manyhands::repository`; `pub(crate) fn of(connection: &rusqlite::Connection, root: &str) -> rusqlite::Result<Option<Publication>>`; `RepositoryService::registration_publication(&self, root: &Path) -> Result<Option<Publication>, ReadError>`; `reconcile_registration(…, publication: Publication)` (its `INSERT` only).

- [ ] **Step 1: Write the failing tests** of design P1: `discovery.rs` `repository_publication_migration_adds_the_column_once` (a registry built with `repositories` lacking the column, on `registry_without_pull_request_mode`'s approach, and one row: the column appears, the row reads `'on'`, a second `migrate_registry` leaves the column list unchanged, `'maybe'` fails the CHECK); `publication_tests.rs` `of_reads_on_off_and_unregistered` and `the_setting_survives_refresh_and_rebuild` (an `off` row written directly; `index refresh` and `index rebuild` keep it; after `repo remove`, `index rebuild` registers the root `on`). E-1's column.
- [ ] **Step 2: Run** each:
  `devenv shell -- cargo test --all-features --locked --lib repository::discovery::tests::repository_publication_migration_adds_the_column_once -- --exact`
  `devenv shell -- cargo test --all-features --locked --lib repository::publication::tests::of_reads_on_off_and_unregistered -- --exact`
  `devenv shell -- cargo test --all-features --locked --lib repository::publication::tests::the_setting_survives_refresh_and_rebuild -- --exact`
  `devenv shell -- cargo test --all-features --locked --test repository_enablement registry_creates_repository_and_discovery_metadata_schema -- --exact`
  Expected: FAIL.
- [ ] **Step 3: Implement** the module, `migrate_repository_publication` called last in `migrate_registry`, `registration_publication`, and `reconcile_registration`'s parameter, every existing caller passing `Publication::On`.
- [ ] **Step 4: Run** the four again. Expected: PASS.
- [ ] **Step 5: Commit** "repository: the registration's publication setting".

## Task 2: `repo enable --local-only` (Design Part A Items 4 To 9, R-3 To R-5, R-23, R-24; PG13)

**Files:** see the File Map. Named edits: E-4 (the flag), E-6 (the preview's enum), E-14 (`RepoEnableInput`, `RepositoryPreviewDto`).

**Interfaces:** Consumes Task 1's `Publication`, `of`, `reconcile_registration`. Produces `RepoEnableInput.local_only: bool`; `enable_direct_with(…, publication: Publication)`; `RepositoryErrorKind::PublicationSettingDiffers` → `invalid_input`; `RepositoryPreviewDto.publication: Option<Publication>` (omitted when `None`).

- [ ] **Step 1: Record the digest first.** Write `bind/repo_tests.rs` `the_enable_digests_are_unchanged_without_the_flag` on the unchanged code: the intent digest of a `RepoEnableInput` without the new field, built with `RepoBinding::from(input).fields(IntentDigest::builder(DigestSalt::Request(<fixed>), "repo enable", &ScopeKey::from_stored("/fixed"), ""))` (Task 0 confirms these names), equals a literal printed by a first run; and `state_digest` over fixed `State::Enable` values (registered and not, a fixed commit `Oid`) equals literals printed by the same run (`repo_tests` is a child module and can call it). Run it, paste the literals, run it again (PASS, exempt from red: it pins unchanged behaviour), and commit "repo enable: pin the digests before --local-only". When Step 4 changes `registered` to `Option<Publication>`, edit only this test's construction of `State::Enable`; its literals stay.
- [ ] **Step 2: Write the failing tests** of design P4: `repo_enable_local_only` with every row of design Testing's P4 (PG13 among them), each with its expected code and, where it registers, the stored setting; the `--prepare` row showing `publication: "off"` with the flag and no `publication` without it; and `enable_recorded_refuses_the_other_setting`.
- [ ] **Step 3: Run** `devenv shell -- cargo test --all-features --locked --lib repository::mutation::bind::repo::tests::repo_enable_local_only -- --exact` and `--lib repository::mutation::bind::repo::tests::enable_recorded_refuses_the_other_setting -- --exact`. Expected: FAIL (no field), then FAIL on behaviour.
- [ ] **Step 4: Implement** design Part A items 4 to 9: the field (E-14's literals get `local_only: false` and `publication: None`), `fields`, the observation (`registered: Option<Publication>`), `state_digest`, `check` with R-23's order, `route_of`, `end_state_holds`, `registers_only`, the setting compared first on any registered root (R-23), `enable_with_setup`'s re-check, the domain's parameter and re-check at both `reconcile_registration` sites, the error kind and its mapping, the preview's optional field, schema (E-6) and human line, the catalog option and `admin.rs` (E-4's `--local-only`), `build.rs`.
- [ ] **Step 5: Run** Step 3's two and Step 1's test, then by exact name: `--test mutation_confirmation a_registration_whose_publication_remote_is_missing_is_refused_at_its_preview -- --exact` and `--test mutation_confirmation a_registered_repository_whose_publication_remote_is_missing_is_refused_at_its_preview -- --exact` (both unchanged); `--test cli repository::enable_an_existing_repository -- --exact` and the two `repo create` prepare tests Task 0 named (their goldens unchanged); `mutation_contract`'s two preview golden tests Task 0 named (unchanged); the `human_admin_tests` that build a `RepositoryPreviewDto` (unchanged output); and `--test cli help::root_help_and_bare_call_match_in_both_modes_without_data -- --exact`, `help::human_help_is_identical_at_small_and_large_columns_and_matches_root_golden -- --exact` and `help::resource_and_command_help_have_scoped_goldens_without_data -- --exact` (E-4). Expected: PASS.
- [ ] **Step 6: Commit** "repo enable: --local-only registers with publication off".

## Task 3: The Code, The Gate And Re-Entry (Design Part B Items 1 To 4 And 9, Part G Items 1 And 3, R-6 To R-8, R-21, R-22, R-26, R-27, R-32; PG1 To PG5, PG11), Test-First With A Design Checkpoint

**Files:** see the File Map. Named edits: E-5, E-6 (the code enums), E-12 (the four goldens).

**Interfaces:** Produces `ResultCode::PublicationOff` (`"publication_off"`, blocked); `pub(crate) enum PublicationGate { Refused, Carries }`; `Command::publication_gate(self) -> PublicationGate`; `publication_gate::check(service: &RepositoryService, command: Command, root: &Path) -> Result<(), Answer>`; `publication_gate::admit(tx: &rusqlite::Transaction, command: Command, place: Place<'_>) -> Result<(), ReadError>`.

- [ ] **Step 1: Write the failing tests.** `command.rs` `every_command_has_the_publication_gate_of_the_design` (P2). `publication_gate.rs` `admit_refuses_an_off_registration`. `tests/mutation_contract.rs` `the_publication_gate_refuses_before_any_write` (PG1, PG2), `the_carries_commands_write_no_remote_state` (PG11, with the no-contact assertions of design P3) and `a_finished_request_replays_after_the_root_is_made_off` (PG5) and `an_old_request_re_entered_after_the_root_is_made_off` (PG4), the first writing the four goldens. E-5.
- [ ] **Step 2: Run**
  `devenv shell -- cargo test --all-features --locked --lib repository::mutation::command::tests::every_command_has_the_publication_gate_of_the_design -- --exact`
  `devenv shell -- cargo test --all-features --locked --lib repository::mutation::publication_gate::tests::admit_refuses_an_off_registration -- --exact`
  `devenv shell -- cargo test --all-features --locked --test mutation_contract the_publication_gate_refuses_before_any_write -- --exact`
  `devenv shell -- cargo test --all-features --locked --test mutation_contract the_carries_commands_write_no_remote_state -- --exact`
  `devenv shell -- cargo test --all-features --locked --test mutation_contract a_finished_request_replays_after_the_root_is_made_off -- --exact`
  `devenv shell -- cargo test --all-features --locked --test mutation_contract an_old_request_re_entered_after_the_root_is_made_off -- --exact`
  `devenv shell -- cargo test --all-features --locked --lib results::tests::result_codes_match_the_design_table_exactly -- --exact`
  Expected: FAIL (the Carries and replay tests may pass on the unchanged code; each row that does is recorded as pinning unchanged behaviour).
- [ ] **Step 2a: Design checkpoint, before any code.** Record in the ledger, for each of PG1 to PG5 and PG11, its test and the line where its outcome will be decided; for PG4, the standing that settles the re-entry (`Standing::NotRun`, R-32), what it leaves in `request_records` with and without a journal row, and the line in `reenter` where the gate reads the setting. The orchestrator approves the checkpoint and posts it on the ticket before Step 3. A row that cannot be implemented as stated stops for the owner.
- [ ] **Step 3: Implement** the code (macro, `recovery` arm, both schema enums), the table, `check` and `admit` in `mutation/publication_gate.rs`, the re-entry gate in `reenter` (R-32), and their calls in `first_call`, the prepare path and the two acceptance sites. Add the four goldens to `CASES` with `MANYHANDS_UPDATE_GOLDEN=1` on `the_publication_gate_refuses_before_any_write` alone.
- [ ] **Step 4: Run** Step 2's seven, then `--lib results::tests::result_code_messages_are_fixed -- --exact`, `--test read_contract published_enumerations_list_exactly_the_registered_values -- --exact`, the two code-coverage tests of `tests/mutation_contract.rs` by the names Task 0 confirmed, and the `outcome_tests.rs` tests that iterate `ResultCode::ALL` (about 1587, 1675, 2198) by exact name. Show P3's refusal table red against a stub `publication_gate` that answers `Carries` for every command (R-27), recorded. Expected: PASS.
- [ ] **Step 5: Commit** "mutation: the publication gate and publication_off".

## Task 4: The Polls And The Host (Design Part B Items 6 To 8, Part F, R-9, R-11, R-12, R-31; PG7 To PG9, PG12)

**Files:** see the File Map. Named edits: E-16, E-17, E-18.

**Interfaces:** Consumes Task 1's `registration_publication` and Task 3's code. Produces `RemotePollError::PublicationOff`, `PollIneligibility::PublicationOff`, `Backend::publication(&self, root: &Path) -> Option<Publication>` (default method).

- [ ] **Step 1: Write the failing tests, and checkpoint.** `remote/poll_tests.rs` `an_off_registration_is_never_polled` (P6: every poll entry, `poll_original_retirement` and `remote_history` included, and `automatic_poll_eligibility_at(&service, root, at(1000))`). P3's refusal table gains `host observe` through `observe_host` (PG7). `scheduler/registration.rs` tests: `an_off_registration_is_not_polled`, with its own test backend that overrides `publication`; `poll_convert`'s tests: `classify_maps_publication_off_to_not_eligible` (`Library::NotEligible`, then `Answer::NotEligible(Disabled)`). Record in the ledger, for PG7, PG8, PG9, PG12 and PG14, its test (PG14's: the `scheduler` read of an off registration's setup, `Gone`) and where its outcome is decided.
- [ ] **Step 2: Run** `--lib repository::remote::poll::tests::an_off_registration_is_never_polled -- --exact`, `--test mutation_contract the_publication_gate_refuses_before_any_write -- --exact`, and `--bin manyhands --features desktop-test-support <path>::an_off_registration_is_not_polled -- --exact` and the same for `classify_maps_publication_off_to_not_eligible` (paths from Task 0). Expected: FAIL.
- [ ] **Step 3: Implement** design Part B items 6 to 8 (the poll's refusal in `poll_probed`) and Part F, with every arm Task 0 Step 5 listed, E-16's and E-17's arms and E-18's forwarding.
- [ ] **Step 4: Run** Step 2's tests, `--bin manyhands --features desktop-test-support <path>::classify_maps_publication_off_to_not_eligible -- --exact`, and the `scheduler_consent_tests.rs` test that checks `OFF_THE_WORKER` by exact name (Task 0 names it). Expected: PASS. Show P6 red against a stub that checks only in `poll_publication_remote` (the `remote_history` and `_observed` rows fail), recorded.
- [ ] **Step 5: Commit** "poll, host observe: refuse an off registration".

## Task 5: Local Comments And The Resume (Design Part C, Part B Item 5, R-10, R-13; PG6, PG10)

**Files:** see the File Map. Named edits: E-6 (the comment's enum), E-15.

**Interfaces:** Produces `CommentPublicationState::NotRequested`.

- [ ] **Step 1: Write the failing tests, and checkpoint.** `comment_publication_tests.rs` `a_comment_in_an_off_registration_is_not_requested` (P5). Record in the ledger, for PG6 and PG10, the test and where its outcome is decided. P3's refusal table gains `operation resume` of a comment made in the off fixture, answering `publication_off` with the remote tables unchanged.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --lib repository::comment_publication_tests::a_comment_in_an_off_registration_is_not_requested -- --exact` and `--test mutation_contract the_publication_gate_refuses_before_any_write -- --exact`. Expected: FAIL.
- [ ] **Step 3: Implement** design Part C (`NotRequested` before the containment check), Part B item 5 (`operation resume`'s refusal after naming), the schema value and its pin (E-6), and E-15's arms. The resume path's mapping of `NotRequested` is defence in depth: the resume refusal answers first, so it is not exercised.
- [ ] **Step 4: Run** Step 2's tests and `--test read_contract published_enumerations_list_exactly_the_registered_values -- --exact`. Expected: PASS.
- [ ] **Step 5: Commit** "comments: nothing pending with publication off".

## Task 6: Reads (Design Part E, R-20)

**Files:** see the File Map. Named edits: E-2, E-6 (the two enums), E-14 (the DTO literals).

- [ ] **Step 1: Write the failing tests.** `human.rs` tests `an_off_registration_says_so`: a list line ending `  publication=off` and an inspection with a `Publication: off` line; an on registration's lines unchanged (exempt). `tests/read_repository.rs` `repo_inspect_and_list_give_the_publication`: on, off, and `null` for an unregistered root.
- [ ] **Step 2: Run** `--bin manyhands-cli human::tests::an_off_registration_says_so -- --exact`, `--test read_repository repo_inspect_and_list_give_the_publication -- --exact`, and the four golden tests of E-2 by the names Task 0 confirmed. Expected: FAIL.
- [ ] **Step 3: Implement** design Part E; rewrite the four goldens with `MANYHANDS_UPDATE_GOLDEN=1` on their tests alone and check that each diff is the one field.
- [ ] **Step 4: Run** Step 2's tests. Expected: PASS.
- [ ] **Step 5: Commit** "repo inspect, repo list: the publication setting".

## Task 7: `context materialize` In The Library (Design Part D Items 2 To 5, R-14, R-16 To R-19, R-25, R-28, R-29)

**Files:** see the File Map. Named edits: E-7, E-8, E-12 (`context_materialize`).

**Interfaces:** Produces `ContextIntent::Materialize`; `ContextMaterializeInput { pub root: PathBuf, pub id: ItemId }`; `Mutation::ContextMaterialize`; `Command::ContextMaterialize` ("context materialize"), `PublicationGate::Carries`.

- [ ] **Step 1: Write the failing tests** `context_materialize_tests.rs` `materialize_from_a_local_branch` (P7), every row of design Testing's P7 through `service.execute`, with its expected outcome or code (the existing refusals' codes from U-4, recorded), and for each refusal: no worktree, the branch at its tip, no new row; and `tests/mutation_contract.rs` `context_materialize_answers` (P10), writing `mutation_v1/context_materialize.json`.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --lib repository::context_materialize_tests::materialize_from_a_local_branch -- --exact` and `--test mutation_contract context_materialize_answers -- --exact`. Expected: FAIL.
- [ ] **Step 3: Implement** the intent in the domain (the guard with the branch-tip closure read and the holds with U-10's reader, both before the existing-worktree answer, and the tree check), the re-exports and widened types, `Command::ContextMaterialize` in every table (Task 0 Step 4's values) and in P2's and the setup gate's tests (E-7), `Mutation::ContextMaterialize`, the binding with R-25's kind and R-28's re-entry answer, `from_stored` and `recorded_effects`, E-8's `HOMES` and conformance row, and the golden with `MANYHANDS_UPDATE_GOLDEN=1` on P10 alone with its `CASES` entry.
- [ ] **Step 4: Run** Step 2's two tests, the two `command.rs` gate tests and every test E-7 touched, E-8's conformance test, and `tests/mutation_contract.rs` `every_bound_command_has_a_golden` and the two code-coverage tests, each by exact name. Show P7 red against a stub intent that behaves as `Create` (the "no branch", "nonconforming", "unfinished record", "retirement" and "closed ticket" rows fail) and against `context prepare`'s `reenter` (the completed-row rows answer `internal_error`), recorded; record whether `context prepare` has the same re-entry defect (R-28). Expected: PASS, apart from the inventory test named in Global Constraints.
- [ ] **Step 5: Commit** "context materialize: a worktree from an existing local branch".

## Task 8: `context materialize` On The Command Line (Design Part D Item 1, Part G Item 2)

**Files:** see the File Map. Named edits: E-4 (the verb), E-9 to E-11.

**Interfaces:** Consumes Task 7's `Mutation::ContextMaterialize`.

- [ ] **Step 1: Confirm red.** Run `devenv shell -- cargo test --all-features --locked --test cli inventory::every_bound_mutation_is_a_catalogued_mutating_verb_less_the_two_exempt -- --exact`. Expected: FAIL (Task 7's recorded exception).
- [ ] **Step 2: Implement** the catalog entry, dispatch and `retirement.rs` `materialize`; the taxonomy row; the `autonomy.md` cell in both trees; E-9 to E-11; the help goldens (E-4) rewritten on their tests alone.
- [ ] **Step 3: Run** Step 1's test, then by exact name: `--test cli inventory::` each test E-9 touched, `--bin manyhands-cli catalog::tests::` the `DESIGN` test, `--test cli skills::every_mutation_sits_in_one_autonomy_column`, the three help tests of Task 2 Step 5, Expected: PASS.
- [ ] **Step 4: Commit** "cli: context materialize".

## Task 9: The Journey (Design P9; Acceptance A1)

**Files:** `tests/cli/local_only.rs` (new), `tests/cli.rs` (its `mod` list).

- [ ] **Step 1: Write the test** `the_local_only_journey` (P9), every step of design Testing's P9, using `tests/cli/repository.rs`'s `Fixture` pattern and `commit_tracked_configuration` for `publication_remote = "origin"`, and `tests/cli/collaboration.rs`'s `SELECT COUNT(*)` reads of the registry. The ticket branch to materialize is made with `git2` in the clone, from a commit that adds a conforming ticket.
- [ ] **Step 2: Run** `devenv shell -- cargo test --all-features --locked --test cli local_only::the_local_only_journey -- --exact`. Expected: PASS. Show it red once against a tree with `publication_gate` answering `Carries` for every command (R-27), recorded; restore it before committing.
- [ ] **Step 3: Commit** "cli: the local-only journey".

## Task 10: The Contracts, RFCs, Audit And Skills (Design D-1 To D-5, D-7, Part G Item 3)

**Files:** see the File Map. Named edit: E-13.

- [ ] **Step 1:** Write D-1 to D-5 and D-7. In the CLI contract, the recovery rows follow Part G item 3 as Task 0 Step 6 confirmed it and name Task 3's goldens; the audit gains `publication_off` in exactly those verbs' code sets; both skill trees get the same text, including that publication off is not a trust boundary.
- [ ] **Step 2: Run** by exact name: `--test cli recovery_tables::` each of its tests, `--test cli exits::` the audit-count tests, `--test cli collaboration_exits::` the C4 and C5 count tests and `the_c4_table_and_reasons_account_for_every_code_of_the_audit`, `--test cli authoring_exits::` its count test if Task 0 found one touched, `--test cli skills::` each of its tests, `--test cli inventory::` the taxonomy test. Expected: FAIL until E-13's counts are applied; then PASS.
- [ ] **Step 3:** Diff `skills/` against `.agents/skills/` for the files touched and confirm the new text is the same in both.
- [ ] **Step 4: Commit** "docs: publication off in the contracts, the audit and the skills".

## Task 11: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved. Then `git merge-tree --write-tree HEAD origin/main`. Expected: no conflicts.
- [ ] **Step 2:** The static gates. Expected: clean.
- [ ] **Step 3: The fast tier**, AGENTS.md's command as written, with `--no-fail-fast`. Expected: PASS, apart from the known desktop-scheduler load flakes, each then passed alone. Record the time.
- [ ] **Step 4: The SSH tier**, derived from `git diff --name-only origin/main...HEAD` against AGENTS.md's table; at planning `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `remote_polling`, `cli_remote` (for `src/repository/remote/`), `mutation_remote` (for `src/repository/mutation/`) and `comment_publication` (for `src/repository/comment_publication*`). Each runs once as `devenv shell -- cargo test --all-features --locked --test <target>`. Expected: PASS. Record the times.
- [ ] **Step 5: Final review.** A fresh reviewer (the most capable model) reviews the whole branch against the design; a fix wave follows if needed, and after it only the targets whose code or tests changed run again.
- [ ] **Step 6:** Update the Cycle document's Acceptance statuses (through `manyhands-documents`) and the ledger. The orchestrator adds the review-ready comment (gates, tiers and times, the named edits applied) and pushes the branch.
- [ ] **Step 7: After review approval only:** commit any owned edit to the ticket's `ticket.md`, save the status as done with `ticket save`, publish with `item sync`, then run `ticket close --prepare` from the main checkout with the key loaded in ssh-agent, show the owner what will merge, publish and be removed, and `--confirm` after the owner's go-ahead. The close performs the merge. Then, through `manyhands-documents` and with the owner's go-ahead for each save and promotion (D-6): tick Cycle 03's boxes in the Wave 07 document; update vh-0tcrp with what is left of it; set this Cycle's three documents' status to done; promote the three. Leave the Cycle document's notes on vh-eqzn3, vh-pwd36 and vh-0tcrp if not yet left. Native CI runs after the merge, on main, only when the owner dispatches it.

## Plan Self-Review

| Acceptance, ruling, edit or amendment | Task |
| --- | --- |
| A1 | 9 |
| A2 | 3, 4, 5 |
| A3 | 2 |
| A4 | 1 |
| A5 | 5 |
| A6 | 4 |
| A7 | 7, 9 |
| A8 | 6 |
| A9 | 3, 7, 8 |
| A10 | 10 |
| A11 | 11 |
| R-1 | 10 |
| R-2 | 1 |
| R-3, R-4, R-5, R-23, R-24 | 2 |
| R-6, R-7, R-8, R-21, R-22, R-26, R-27, R-32 | 3 |
| R-9, R-11, R-12, R-31 | 4 |
| R-10, R-13 | 5 |
| R-20 | 6 |
| R-14, R-16, R-17, R-18, R-19, R-25, R-28, R-29 | 7 |
| E-1 | 1 |
| E-4 | 2 (the flag), 8 (the verb) |
| E-14 (`RepoEnableInput`, `RepositoryPreviewDto`) | 2 |
| E-5 | 3 |
| E-6 | 2, 3, 5, 6 |
| E-16, E-17, E-18 | 4 |
| PG1, PG2, PG3, PG4, PG5, PG11 | 3 |
| PG13 | 2 |
| PG6, PG10 | 5 |
| PG7, PG8, PG9, PG12, PG14 | 4 |
| PG15 | 0 (listed; out of scope) |
| E-15 | 5 |
| E-2, E-14 (the read DTOs) | 6 |
| E-7, E-8 | 7 |
| E-9, E-10, E-11 | 8 |
| E-12 | 3, 7 |
| E-13 | 10 |
| D-1 to D-5, D-7 | 10 (D-1's taxonomy row in 8) |
| D-6 | 11 |
| U-2, U-3, U-5, U-6, U-7, U-10 | 0 |
| U-4 | 7 |
| Review Focus 1 | 0, 3 |
| Review Focus 2 | 2 |
| Review Focus 3 | 3, 4 |
| Review Focus 4 | 7, 9 |
| Review Focus 5 | 2 |

Checked: every design Part and Testing item has a task; every new test is named with its exact-name command; the interfaces of Tasks 1, 2, 3, 4, 5 and 7 are the names later tasks use (`Publication`, `registration_publication`, `publication_gate::check`/`admit`, `ResultCode::PublicationOff`, `Mutation::ContextMaterialize`); no commit lands a code without its golden or a verb without its taxonomy row, cell and help goldens; the SSH targets edited for compilation run only at Task 11.
