---
id: 01M91GF75ZJ25RDTCM4644PCZW
title: 'Wave 07 Cycle 01 Implementation Plan: Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 01 Implementation Plan: Ticket Fields

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give tickets `queue`, `priority` and `assignee`, which people set, and the worker record `worker` and `worker_since`: read as the relationship keys are read, owned by Manyhands, written by `ticket create` and `ticket save`, indexed, filtered with "any of" lists, ordering ready and blocked work and each batch of the plan, and shown by `ticket show`.

**Architecture:** A canonical reader (`src/canonical/fields.rs`) beside the relationship reader; the three fields people set travel as `TicketFieldsWrite` through the CLI, the binding (outside `options`, as the `metadata` patch does) and `apply_ticket_write_options`; five index columns through the item-read migration; field problems in the same list as relationship problems on both read paths; a flattened `TicketFieldsDto` on `ItemDto`; `TicketFilter` with list conditions; the priority order applied at the read layer, with `TicketGraph` untouched.

**Tech Stack:** Rust, `serde_yaml` 0.9, `rusqlite`, clap 4, the repository's test support (`tests/support/`), golden fixtures.

**Spec:** [Cycle 01 design](2026-12-04-wave-07-cycle-01-ticket-fields-design.md), under the [Cycle document](../Cycles/wave-07-cycle-01-ticket-fields.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-04 (Cycle document decision 11): revision 4 (`c3dbaf9d`), with the approval's edits in revision 5 (the status) and the closure's in revision 6 (the status). Revision 1 (`40266e5a`) had two independent reviews, and revisions 2 (`90fa0d17`) and 3 (`776df7b7`) a scoped re-review each (design Review Record); revisions 4 to 6 have not been independently reviewed. Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the final review. Implementation: **done**: the owner approved the review on 2026-12-05, and the ticket was closed and merged on 2026-12-05 at `831efe63`; the execution ledger `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md` records each task.

## Global Constraints

**Precondition.** The owner has approved the three documents and the named test edits E-1 to E-13, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents, never use `git stash`, and never edit ticket, comment or ledger files.

**Where.** Every task runs in `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M91AKV7NSDNE44YMYNP7WHWW` on `manyhands/ticket/01M91AKV7NSDNE44YMYNP7WHWW`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked` and `--all-features`, as the gates are, so one crate graph is built (design R-24). One cargo command at a time on this machine (memory pressure ends the whole session). The compile check between steps is `devenv shell -- cargo check --locked --all-features --all-targets`, which builds the desktop and every test target.

**Registry.** Never run this branch's CLI or desktop against the owner's registry. Ticket operations run only from the up-to-date main checkout, `/home/vhodges/work/src/manyhands`, as `devenv shell -- cargo run --locked --bin manyhands-cli -- … --repo /home/vhodges/work/src/manyhands …`. Comments and the close sign through ssh-agent, with the key the owner has loaded; without it they answer `unlock_required` and the step goes to the owner.

**Scope.** Library, CLI, schemas, goldens, the four RFCs, the two skills and the overview's errors reference in both trees, the ledger, and at closure the managed documents. Under `src/desktop/` only the compile-level edits the new fields force (design Part C item 8, E-9). A step that seems to need anything else stops for the owner.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name, one filter per run: `devenv shell -- cargo test --locked --all-features --lib <module path>::<test> -- --exact` for a library unit test; `devenv shell -- cargo test --locked --all-features --test <target> <path>::<test> -- --exact` for an integration test; `devenv shell -- cargo test --locked --all-features --bin manyhands-cli <path>::<test> -- --exact` for a CLI unit test. Task 0 confirms each module path this plan names and the ledger records any correction. A run of zero tests is a failed step. A test command between steps that runs past about 15 minutes is stopped, narrowed and noted in the ledger.
- Every new test is the cheapest layer that catches its regression (design, Testing). Variations are rows of one table. No SSH-harness case. No real waits.
- **Every new check fails first.** Each new test or row is run red once, before its code or against a stub, and the red run is recorded in the ledger. A row that pins unchanged behaviour is exempt and recorded as such.
- The local gate runs once, in Task 9: the fast tier of AGENTS.md with `--no-fail-fast`, then the SSH targets `mutation_remote`, `comment_publication` and `cli_remote`, and any other target Task 0's mapping of touched paths selects (design R-22; a new field at its default in a struct literal of a shared, non-`ssh_*` support file selects none; any other shared-support edit is mapped, and run when unsure). After a fix wave only the targets whose code or tests changed run again.

**Test edits.** Only the design's E-1 to E-13, at the sites Task 0's greps list under E-8 and E-9. A further one is logged as E-14 onwards with its reason; an edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Goldens.** Regenerate only with `MANYHANDS_UPDATE_GOLDEN=1` on the one test that writes the file, then read the diff. The expected changes are: the five new keys on every item (Task 2b); TICKET_A's `priority` moving out of `unknown_metadata` (Task 2b); the order of a ready, blocked or plan list (Task 7 only); the help's new options and summaries (Tasks 6 and 7). A `read_v1` golden is then also checked by the `tests/cli/relationships.rs` test that compares it (design E-7). Anything else stops the task.

**Intermediate commits.** Every commit compiles and passes the static gates: a type, field or function is added in the task that first uses it from production code (a field with no reader fails `clippy -D warnings`), and an exhaustive match gets its arms in the task that adds the variant.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9, and whenever main moves (Cycle 03 runs in parallel). Never rebase.

**Publish.** After each task's commit the orchestrator publishes the ticket branch with `item sync --id 01M91AKV7NSDNE44YMYNP7WHWW` from the main checkout and checks that the worktree's `HEAD` equals `git ls-remote origin refs/heads/manyhands/ticket/01M91AKV7NSDNE44YMYNP7WHWW` (design R-23).

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 9, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-9h0d1 after Tasks 0, 2b, 5 and 7 and at review-ready, each covering every task since the last: its commits, the tests that ran, the edits applied. From the main checkout: `devenv shell -- cargo run --locked --bin manyhands-cli -- comment add --repo /home/vhodges/work/src/manyhands --id 01M91AKV7NSDNE44YMYNP7WHWW --input <file outside the repository> --non-interactive --json --request-id <ULID>`. Commit any owned edits to the ticket worktree first: the comment publishes the branch.

## Review Focus

- A hand-written priority in a form YAML resolves (`+1`, `0x1`, `0b1`, `-0`) reads as that integer, and one it does not (`"1"`, `01`, `1.0`) is a problem, never a silent zero. Rows in Task 1's table.
- A save that sets one field on a ticket whose other field is invalid keeps the invalid value as written, and the problem stays listed. Task 5's `ticket_fields_are_set_cleared_and_kept`.
- A create with fields retried after its result was lost completes with the fields, as the `metadata` patch's does (a save's re-entry keeps them by construction, design Part C item 3). Task 4's `a_ticket_create_with_fields_retried_after_the_cache_is_lost`.
- A ticket with a field problem and a computed relationship problem lists them in one order in a list and in `show`, so `show` does not read the index as behind. A row of Task 2a's test.
- A `--priority` value with a sign, a fraction, hex, trailing text or more than ten digits is a `usage_error`, not a silent truncation. Rows in Task 6's CLI table.

---

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`; the ticket's status | — |
| 1 | `src/canonical.rs` (module, re-exports, `FIELD_KEYS`, a crate-private time helper), new `src/canonical/fields.rs` and `fields_tests.rs`, `src/canonical/metadata.rs` (`TICKET_KEYS`), `metadata_tests.rs` (E-2), `tests/cli/content.rs` (E-3) | 0 |
| 2a | `src/results.rs`, `src/results_tests.rs` (E-1), `src/repository/read/mod.rs`, `src/repository/discovery.rs` (`ObservedItem.fields`, `ITEM_READ_COLUMNS`), `src/repository.rs` (`persist_context`, the problem rows), `src/repository/read/items.rs` (`FIELD_PROBLEMS`, the stored-code read, field problems in `Relationships.problems` on both paths), `items_tests.rs`, `schemas/v1/problem.schema.json`, `index_problem.schema.json`, `tests/read_items.rs` (A2's problem rows) | 1 |
| 2b | `src/repository/discovery.rs` (`UnknownMetadata::from_ticket`), `src/repository/read/items.rs` (`StoredItem.fields`, `stored_items`, `StoredItem::observed`, the stored-value checks, `remove_relationship_keys`, show, `same_indexed_metadata`, `bare_item`), `src/repository/read/dto.rs` (`TicketFieldsDto`, `ItemDto.fields`), `src/repository.rs` or `src/repository/read/mod.rs` (export), `schemas/v1/item.schema.json`, `tests/read_items.rs` (A2's values, E-6, E-12, E-13), goldens (E-7), `ItemDto` literal sites (E-9) | 2a |
| 3 | `src/bin/manyhands-cli/human.rs`, `human_tests.rs` (A9, E-4) | 2b |
| 4 | `src/repository.rs` (`TicketFieldsWrite`, `TicketWriteOptions.fields`, `RelationshipWrite`'s doc, `apply_ticket_write_options`), `src/repository/mutation/bind/ticket.rs`, `bind/mod.rs`, `digest_compat_tests.rs` (A5, E-10), `tests/local_authoring.rs`, `tests/mutation_replay/bindings.rs`, `cache_loss.rs`, `src/desktop/services/requests/build.rs`, `src/bin/manyhands-cli/authoring.rs` (default `fields` in its two literals), input literal sites (E-9, including `src/repository/comment_publication_tests.rs`) | 2b |
| 5 | `src/bin/manyhands-cli/authoring.rs`, `input.rs`, `schemas/input/v1/ticket_create.schema.json`, `ticket_save.schema.json`, `tests/cli/ticket_authoring.rs` (A4) | 4 |
| 6 | `src/repository/read/items.rs` (`TicketFilter`, `PresenceFilter`, `matches`), `items_tests.rs` (A7), `src/bin/manyhands-cli/catalog.rs` (options, `OptionSpec.repeatable`), `catalog_tests.rs` (E-11), `parse.rs`, `dispatch.rs`, `tests/cli/relationships.rs` (A7), help goldens (E-11), the `TicketFilter` sites (E-8) | 5 |
| 7 | `src/repository/read/items.rs` (`ticket_priority_order`, `TicketOrder`, `list_tickets_ordered`), `items_tests.rs` (A8), `graph.rs`, `dto.rs` (doc), `catalog.rs` and `catalog_tests.rs` (`--order`, E-11), `dispatch.rs`, `tests/read_relationships.rs` (A8, E-5), `tests/cli/content.rs` (A8), ready, blocked and plan goldens and `help_ticket_list.json` (E-7, E-11) | 6 |
| 8 | `docs/RFC/canonical-content-and-comment-schema.md`, `repository-index-persistence-and-refresh.md`, `cli-contract.md`, `ticket-relationships-and-short-codes.md`, and in `skills/` and `.agents/skills/` `manyhands-tickets`, `manyhands-finding-work`, `manyhands-polling-and-index` and `manyhands-overview/references/errors-and-exit-codes.md` (D-1 to D-5) | 7 |
| 9 | the Cycle document, the Wave 07 document and the three planning documents through `manyhands-documents` (D-6) | 8 |

## Task 0: Preflight, References, Ledger

**Files:** create the ledger `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md` (sections: Baseline, Task log, Rulings made in execution, Test edits applied, Gate runs).

- [ ] **Step 1:** In the worktree, `git status` is clean; `git fetch origin && git merge origin/main` (never rebase); record the base SHA and the merge commit. Read `git show origin/main:AGENTS.md` and note any change to the Testing Strategy or the local gate.
- [ ] **Step 2:** Re-check every path, name and signature the design's Baseline Facts cite, by the quoted text; record each that moved.
- [ ] **Step 3:** List the E-8 sites: `grep -rn 'TicketFilter {' src tests` and keep those that set `status`, `ticket_type` or `project`; for `every_item_read`, a helper, record the tests that call it. List the E-9 sites: `grep -rnw 'ItemDto {\|StoredItem {\|ObservedItem {\|TicketCreateInput {\|TicketSaveInput {\|TicketWriteOptions {' src tests`, keeping struct literals only: not `-> ItemDto {` return types, `impl … for ItemDto {` blocks, other types whose names end in `ItemDto`, or `..` updates that already default the rest. Record both lists, and the production literals among them (design Part C item 8).
- [ ] **Step 4:** Map every file the E-8 and E-9 lists and the File Map name through AGENTS.md's SSH table; record the SSH targets the gate runs (at least `mutation_remote`, `comment_publication`, `cli_remote`).
- [ ] **Step 5:** Confirm, in `src/` (the desktop included) and `tests/`, that no other test asserts the order of more than one ready, blocked or plan ticket, and that no test or skill uses `priority`, `queue`, `assignee`, `worker` or `worker_since` in a ticket `metadata` patch or `--metadata` filter. Read which item kind `content_show_escapes_metadata_but_preserves_requested_body_bytes` uses (E-4). Record findings as E-14 onwards.
- [ ] **Step 6:** Confirm the module paths of the tests this plan names (`human::tests`, `read::items::tests` or its real path, `mutation::digest_compat_tests`, `results::tests`, `catalog::tests`, `parse::tests`, the `cli` and `mutation_replay` submodules) and record the exact filter strings.
- [ ] **Step 7:** Confirm the approval notes were left (vh-wahys; Cycles 02, 04, 05 and 06 on what this Cycle gives them). Save the ticket's status `in_progress` with `ticket save` from the main checkout (commit owned `ticket.md` edits first), as vh-4wqvr did.
- [ ] **Step 8:** Commit the ledger; publish; post the Task 0 checkpoint comment.

## Task 1: The Reader And The Owned Keys (Design Parts A and B; R-1 to R-5; Acceptance A1, A3)

**Files:**
- Create: `src/canonical/fields.rs`, `src/canonical/fields_tests.rs`
- Modify: `src/canonical.rs` (declare `pub mod fields;` as `metadata` is; `pub use fields::{…}`; `pub const FIELD_KEYS` beside `RELATIONSHIP_KEYS`; a crate-private helper with `parse_time`'s rules), `src/canonical/metadata.rs` (`TICKET_KEYS`)
- Test: `src/canonical/fields_tests.rs`, `src/canonical/metadata_tests.rs` (E-2), `tests/cli/content.rs` (E-3)

**Interfaces:**
- Produces: `canonical::FIELD_KEYS: [&str; 5]`, `canonical::PRIORITY_MAX: u32 = 2_147_483_647`, `canonical::TicketFields { queue: Option<String>, priority: Option<u32>, assignee: Option<String>, worker: Option<WorkerRecord>, problems: Vec<FieldProblemCode> }` (`Default`), `canonical::WorkerRecord { worker: String, since: OffsetDateTime }`, `canonical::FieldProblemCode { InvalidQueue, InvalidPriority, InvalidAssignee, InvalidWorker }` with `ALL: [Self; 4]`, `canonical::ticket_fields(&Ticket) -> TicketFields`, `canonical::is_valid_queue(&str) -> bool`, `canonical::is_valid_identity(&str) -> bool`, `canonical::is_valid_priority(u64) -> bool`.

- [ ] **Step 1: Write the failing table test** `each_form_of_each_field` in `fields_tests.rs`: each row is front matter text for a ticket and the expected `TicketFields`. Rows, at least: none of the keys (default, no problems); `queue: implementation`; `queue: ""`, `queue: "a\tb"`, `queue: 7` and `queue: [a, b]` (`InvalidQueue`); `queue: null` (absent, no problem); `priority: 0`, `priority: 2147483647`; `priority: +1`, `0x1` and `0b1` (1) and `-0` (0); `priority: "1"`, `01`, `1.0`, `true`, `-1`, `2147483648` (`InvalidPriority`); `assignee: Ada Lovelace <ada@example.com>`; assignees without `@`, with two `@`, with no space before `<`, with a trailing space in the name, with an empty name, of 257 bytes (`InvalidAssignee`); `worker` and `worker_since: 2026-12-04T10:00:00Z` (a record); `worker` alone, `worker_since` alone, `worker` with `worker_since: null`, `worker_since: 2026-12-04T10:00:00+01:00`, `worker_since: tomorrow`, `worker: not-an-identity` with a good time (`InvalidWorker`, `worker: None`); all four bad at once (problems in the order queue, priority, assignee, worker). Each row also asserts that the ticket parsed (conforming) and that `ticket.unknown` is unchanged.
- [ ] **Step 2: Run it red:** `devenv shell -- cargo test --locked --all-features --lib canonical::fields::tests::each_form_of_each_field -- --exact` fails to compile or fails.
- [ ] **Step 3: Implement** the Interfaces above in `src/canonical/fields.rs` to design Part A items 3 to 5. `worker_since` uses a crate-private helper in `canonical.rs` that applies `parse_time`'s rules (a YAML string, `Rfc3339`, offset UTC), not a copy of them.
- [ ] **Step 4: Run it green** (the Step 2 command).
- [ ] **Step 5: Owned keys.** Add the five keys to `TICKET_KEYS` (`[&str; 15]`) and update its doc comment. Apply E-2 (each of the five owned for a ticket; none owned for a document or a comment; each refused in a ticket patch) and E-3 (the five among the `usage_error` rows). Run each red before the constant changes and green after: `devenv shell -- cargo test --locked --all-features --lib canonical::metadata::tests::owned_keys_are_the_ones_the_parser_takes_out -- --exact`, the same for `a_patch_is_refused_at_its_first_bad_entry`, and `devenv shell -- cargo test --locked --all-features --test cli content::lists_filter_by_metadata_and_refuse_keys_they_never_hold -- --exact`.
- [ ] **Step 6:** Static gates; commit "feat(canonical): read ticket fields and own their keys"; publish; ledger.

## Task 2a: Problem Codes And The Index (Design Part D items 1-5 and 7; R-6, R-10, R-20; Acceptance A2, A6)

**Files:** see the File Map. **Interfaces:**
- Consumes: Task 1's `ticket_fields`, `TicketFields`, `FieldProblemCode`.
- Produces: `ProblemCode::{InvalidQueue, InvalidPriority, InvalidAssignee, InvalidWorker}` (`"invalid_queue"` stored as `"invalid-queue"`, and so on, with design Part D item 5's guidance), placed after `InvalidSlug`; `FIELD_PROBLEMS: [ProblemCode; 4]`; `ObservedItem.fields: canonical::TicketFields`; the five `discovered_items` columns.

- [ ] **Step 1: Write the failing tests.** `each_field_problem_is_stored_under_its_registry_string` in `items_tests.rs`, the twin of `each_relationship_problem_is_stored_under_its_registry_string` over `FieldProblemCode::ALL` and `FIELD_PROBLEMS`. `a_bad_field_value_is_a_problem_on_a_readable_ticket` in `tests/read_items.rs` (copy the fixture setup of the nearest relationship-problem test there), its problem rows: ticket A with `queue: ""`, `priority: "1"`, `assignee: nobody` and `worker` without `worker_since`, ticket C with `priority: "1"` and a `deps` entry naming a document; after a refresh, `list_tickets` and `show_item` give A with its ID, title and other fields, and `problems` ending `invalid_queue`, `invalid_priority`, `invalid_assignee`, `invalid_worker`, each with no detail; C's `problems` are `invalid_priority` then `relationship_not_a_ticket`, the same in list and `show`, and its `show` index state is not `stale` for that reason.
- [ ] **Step 2: Run each red** by exact name.
- [ ] **Step 3: Problem codes.** The four `ProblemCode`s, their mapping from `FieldProblemCode`, `FIELD_PROBLEMS` and the stored-code read of either list, the names in both problem schemas; apply E-1. Run `results::tests::problem_codes_have_unique_snake_case_strings_and_fixed_guidance` and `results::tests::stored_problem_codes_map_to_the_registry` green.
- [ ] **Step 4: Index.** `ObservedItem.fields`; the five `ITEM_READ_COLUMNS` entries; `persist_context` writes the five values (invalid as null, `worker_since` as `closed_at` is); the field problems written to `item_problems` after the relationship problems, `detail` NULL. The field problems join `Relationships.problems` after the stored relationship problems on both paths, before `relate()` (design Part D item 7).
- [ ] **Step 5:** Run Step 1's tests green, then the migration tests `a_migration_waits_for_one_in_progress_and_adds_only_what_is_still_missing`, `migrations_started_together_all_succeed` and `migrating_twice_adds_each_item_read_column_once` (`--lib`, path confirmed in Task 0).
- [ ] **Step 6:** Static gates; commit "feat(index): store ticket fields and their problems"; publish; ledger.

## Task 2b: The Fields In Reads (Design Part D items 6, 8, 9 and Part G items 1-2; R-15, R-17, R-21; Acceptance A2, A6, A9)

**Files:** see the File Map. **Interfaces:**
- Consumes: Task 2a's columns and `ObservedItem.fields`.
- Produces: `pub struct TicketFieldsDto { pub queue: Option<String>, pub priority: Option<u32>, pub assignee: Option<String>, pub worker: Option<String>, pub worker_since: Option<String> }` (`Default`, `Serialize`), exported where `ItemDto` is; `ItemDto { …, #[serde(flatten)] pub fields: TicketFieldsDto, … }` after `team`; `StoredItem.fields`, readable by the filter and the order (Tasks 6 and 7).

- [ ] **Step 1: Extend the failing tests.** `a_bad_field_value_is_a_problem_on_a_readable_ticket` gains its value rows: A's five fields null; ticket B with valid values of all five gives them (`worker_since` in `closure.closed_at`'s format) and no problems; no ticket's `unknown_metadata` holds any of the five keys; a document holding the five keys keeps them in `unknown_metadata` with no problem. Apply E-12 (as the design words it: TICKET_B's fields written in that test only, the five columns dropped by the test, null and `stale` before the refresh, the values after) and E-13 (R-21's stored values in the list-and-show tamper test).
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part D items 6, 8 and 9 and Part G items 1 and 2: `StoredItem.fields`, the select, `StoredItem::observed`, the stored-value checks; `TicketFieldsDto`, `ItemDto.fields` (with `fields: TicketFieldsDto::default()` at every E-9 `ItemDto` literal and in `bare_item`), lists from the row and `show` from `ticket_fields(ticket)`; the desktop's production literal at `src/desktop/model/drafts/create.rs:130`; `same_indexed_metadata` comparing `fields`; `UnknownMetadata::from_ticket` and `remove_relationship_keys` also taking out `FIELD_KEYS`; the item schema's five required, nullable properties (`priority` `["integer", "null"]`, `minimum` 0).
- [ ] **Step 4:** Run Step 1's tests green: `a_bad_field_value_is_a_problem_on_a_readable_ticket`, `an_index_from_before_relationships_gains_them_is_marked_and_reads_as_stale` and `a_stored_relationship_row_that_discovery_could_not_have_written_fails_the_read` (`--test read_items`).
- [ ] **Step 5: E-6 and E-7.** Apply E-6 and run `--test read_items lists_carry_closed_by_and_unknown_metadata_and_open_no_item_file`. Regenerate each item golden through the test that writes it, read every diff (Global Constraints, Goldens: the five keys and TICKET_A's priority only, no reorder), then run the `tests/cli/relationships.rs` tests that also compare the `read_v1` ready and blocked goldens.
- [ ] **Step 6:** Compile check; static gates; commit "feat(read): ticket fields in lists and show"; publish; ledger; Task 2b checkpoint comment.

## Task 3: Human `show` (Design Part G item 3; R-16, decision 9; Acceptance A9)

**Files:** Modify `src/bin/manyhands-cli/human.rs` (`item_show`); Test `src/bin/manyhands-cli/human_tests.rs`.

- [ ] **Step 1: Write the failing test** `ticket_show_prints_the_fields_after_team`: a ticket `ItemDto` with all five fields set and one metadata key prints, in order, `Team: …`, `Queue: implementation`, `Priority: 2`, `Assignee: Ada Lovelace <ada@example.com>`, `Worker: impl-1 <noreply@manyhands.invalid>`, `Worker since: <time>`, then `Metadata: …`; a ticket with no fields prints `Queue: -`, `Priority: -`, `Assignee: -` and no `Worker` lines; a document prints none of the five lines; a queue holding an escape character prints it escaped as `field` escapes today.
- [ ] **Step 2:** Run it red: `devenv shell -- cargo test --locked --all-features --bin manyhands-cli human::tests::ticket_show_prints_the_fields_after_team -- --exact` (path confirmed in Task 0).
- [ ] **Step 3:** Implement in `item_show` per design Part G item 3; apply E-4.
- [ ] **Step 4:** Run the new test and `human::tests::content_show_escapes_metadata_but_preserves_requested_body_bytes` green.
- [ ] **Step 5:** Static gates; commit "feat(cli): show ticket fields"; publish; ledger.

## Task 4: Library Writes (Design Part C items 1-5 and 8; R-7, R-8, R-19; Acceptance A4, A5)

**Files:** see the File Map. **Interfaces:**
- Consumes: Task 1's `is_valid_queue`, `is_valid_priority`, `is_valid_identity`.
- Produces: `pub struct TicketFieldsWrite { pub queue: RelationshipWrite<String>, pub priority: RelationshipWrite<u32>, pub assignee: RelationshipWrite<String> }` (`Default`), exported where `TicketWriteOptions` is; `TicketWriteOptions.fields: TicketFieldsWrite`; `TicketCreateInput.fields` and `TicketSaveInput.fields: TicketFieldsWrite`; `pub(crate) fn fields_field(builder: IntentDigestBuilder, fields: &TicketFieldsWrite) -> IntentDigestBuilder` in `bind/mod.rs`.

- [ ] **Step 1: Write the failing tests.** `requests_with_fields_digest_each_only_when_present` (digest_compat_tests): a create and a save with default `fields` give the hex `requests_without_metadata_digest_as_before` pins; setting each of the three, clearing each on save, and a different value each give a digest unlike the others. `ticket_fields_keep_their_place_and_new_ones_follow` (local_authoring): a ticket file with `wave: '07'`, `priority: 3`, `cycle: '01'` saved with `priority` 1 and `queue` `implementation` writes `wave`, `priority: 1`, `cycle`, `queue` in that order before the struct fields; a save clearing `priority` removes the line and leaves the rest. `a_finished_fields_request_replays_and_another_value_is_a_mismatch` (bindings): copy `a_finished_metadata_request_replays_its_stored_answer` and `the_same_request_with_another_metadata_patch_is_a_mismatch` with `fields` in place of the patch, in one test. `the_binding_refuses_bad_fields_before_reading` (bindings): library calls with a bad `Set` of each field and a `Clear` on create, each `invalid_input` with nothing written. `a_ticket_create_with_fields_retried_after_the_cache_is_lost` (`tests/mutation_replay/cache_loss.rs`): copy `a_ticket_create_with_metadata_retried_after_the_cache_is_lost` with `fields`.
- [ ] **Step 2:** Run each red, by exact name.
- [ ] **Step 3: Implement** design Part C items 1 to 5: the type, `apply_ticket_write_options` (after `deps`, before the patch; queue, priority, assignee), the binding's own `fields` merged in `write_options()`, `validate()` (each `Set` checked; `Clear` on create refused; both `invalid_input`), `fields_field` called after `metadata_field`. Apply E-10 and the E-9 input literals; the desktop's two literals and the CLI's two take `fields: Default::default()`.
- [ ] **Step 4:** Run Step 1's tests and `requests_without_metadata_digest_as_before` green (its hex unchanged).
- [ ] **Step 5:** Compile check; static gates; commit "feat(mutation): write ticket fields"; publish; ledger.

## Task 5: CLI Inputs (Design Part C items 6-7; R-9; Acceptance A4)

**Files:** Modify `src/bin/manyhands-cli/authoring.rs`, `src/bin/manyhands-cli/input.rs`, `schemas/input/v1/ticket_create.schema.json`, `ticket_save.schema.json`; Test `tests/cli/ticket_authoring.rs`.

**Interfaces:**
- Consumes: Task 4's `TicketFieldsWrite` and the inputs' `fields`; Task 1's forms.
- Produces: `InputObject::optional_priority(&self, field: &'static str) -> Result<Option<u32>, InputError>` and `InputObject::tristate_priority(&self, field: &'static str) -> Result<RelationshipWrite<u32>, InputError>` (a JSON number `as_u64` reads and `is_valid_priority` accepts; otherwise `WrongType` naming "a whole number from 0 to 2147483647"); an input error naming a field whose text fails its form.

- [ ] **Step 1: Write the failing tests** with the `Tickets` helper (`Tickets::contract()`, `call`, `show`, `equal_values`, `checkpoint`). `ticket_fields_are_set_cleared_and_kept`: create with the three, `show` gives them; a save setting each in turn keeps the others (`equal_values` over every other field, and the three fields asserted explicitly, since `equal_values` does not compare them); a save with `null` for each removes it; a ticket whose file has `assignee: nobody` (written into the fixture before the save) keeps it as written after a save that sets only `queue`, and still lists `invalid_assignee`; a save with the first observation, after another save changed the same key, answers `external_change`; a save setting `queue` to the value it has, with nothing else, answers `already_applied`. `ticket_field_inputs_are_refused`: a table of inputs, each answering `invalid_input` with exit 2 and the file unchanged: `queue` `""`, `queue` with a control character, `priority` `"1"`, `1.5`, `1.0`, `-1`, `2147483648`, `assignee` `"nobody"`, `"queue": null` and `"priority": null` on create, `worker` and `worker_since` on create and on save.
- [ ] **Step 2:** Run each red: `devenv shell -- cargo test --locked --all-features --test cli ticket_authoring::<name> -- --exact`.
- [ ] **Step 3: Implement** design Part C items 6 and 7.
- [ ] **Step 4:** Run them green, and `input_schemas::every_input_schema_uses_only_the_checked_keywords_and_is_closed` and `input_schemas::every_example_input_validates_against_its_schema`.
- [ ] **Step 5:** Static gates; commit "feat(cli): ticket field inputs"; publish; ledger; Task 5 checkpoint comment.

## Task 6: Filters (Design Part E; R-11, decisions 7 and 8; Acceptance A7, A9)

**Files:** see the File Map. **Interfaces:**
- Consumes: Task 2b's `StoredItem.fields`.
- Produces: design Part E's `TicketFilter` and `pub enum PresenceFilter { Any, AnyOf(Vec<String>), Absent }` (`Default` = `Any`), exported where `TicketFilter` is; `OptionSpec.repeatable: bool`.

- [ ] **Step 1: Write the failing tests.** `field_filters_match_any_of_within_and_all_across` (items_tests, over `StoredItem` rows built as the file's other filter tests build them): one value, two values ("any of"), two flags together ("and"), `team`, `priority`, `PresenceFilter::Absent` on `queue` and `assignee`, an empty list and `AnyOf(vec![])` as no condition, a document never matching a non-empty `ticket_type` list, case-sensitive comparison. `repeated_field_flags_and_their_usage_errors` (tests/cli/relationships.rs): for each of `ticket list`, `ready`, `blocked` and `plan`, `--status a --status b` returns tickets of either status; `--team`, `--queue`, `--assignee`, `--priority`, `--no-queue` and `--no-assignee` each select as the library does; `--no-queue` selects a ticket whose file has `queue: ""`; `--queue ""` returns no ticket; `usage_error` (exit 2) for `--queue x --no-queue`, `--assignee x --no-assignee`, and `--priority` `1x`, `+1`, `0x1`, `1.0`, `-1`, `2147483648`, `00000000001`. Apply E-11's catalog rows for the four verbs.
- [ ] **Step 2:** Run each red.
- [ ] **Step 3: Implement** design Part E. Apply E-8 at the Task 0 sites. `--slug` and `--closure` stay single-valued. Regenerate the help goldens (E-11) and read their diff.
- [ ] **Step 4:** Run Step 1's tests, each E-8 test (for `every_item_read`, the tests Task 0 recorded), `catalog::tests::catalog_publishes_only_the_available_verbs_options_and_requirements`, `help::human_help_is_identical_at_small_and_large_columns_and_matches_root_golden`, `help::resource_and_command_help_have_scoped_goldens_without_data`, `inventory::every_verb_s_own_help_answers_with_its_catalog_options` and `--bin manyhands-cli parse::tests::repeated_flags_and_values_keep_the_last_value` (unchanged) green.
- [ ] **Step 5:** Compile check (the desktop's `TicketFilter::default()` sites); static gates; commit "feat(read): ticket field filters"; publish; ledger.

## Task 7: Order (Design Part F; R-13, R-14, decisions 1 and 6; Acceptance A8)

**Files:** see the File Map. **Interfaces:**
- Produces: `pub(super) fn ticket_priority_order(tickets: &mut [&StoredItem])`; `pub enum TicketOrder { #[default] Changed, Priority }`; `impl RepositoryService { pub fn list_tickets_ordered(&self, repo: &ResolvedRepository, filter: &TicketFilter, order: TicketOrder) -> Result<ItemListDto, ReadError> }`, beside `list_tickets`, which keeps its signature and behaviour.

- [ ] **Step 1: Write the failing tests.** `ticket_priority_order_puts_priorities_first_then_ids` (items_tests, a table over `StoredItem` rows): priorities ascending first, ties by ID, no priority last by ID, activity ignored. `ready_blocked_and_plan_batches_go_by_priority_then_id` (read_relationships): tickets created in ID order A < B < C < D with no priorities, touched so that their activity order is D, C, B, A, give `ticket_readiness` A, B, C, D (oldest first); with `priority` C 0, A 5 and none on B and D, they give C, A, B, D; the same for a blocked set; a plan batch holding A to D lists C, A, B, D with its batch number unchanged, and the critical path is as before. `ticket_list_order_priority_and_changed` (tests/cli/content.rs): `ticket list --order priority` lists by priority then ID; `--order changed`, no `--order`, and `--ready` without `--order` give the list order; a nonconforming entry follows the tickets in both orders. Apply E-11's `--order` row in the catalog test.
- [ ] **Step 2:** Run each red.
- [ ] **Step 3: Implement** design Part F; apply E-5; regenerate the ready, blocked and plan goldens and `help_ticket_list.json` only where their tests fail, reading each diff.
- [ ] **Step 4:** Run Step 1's tests, E-5's test, `ticket_ready_matches_its_schema_and_golden`, `ticket_blocked_matches_its_schema_and_golden`, `ticket_plan_matches_its_schema_and_golden`, the `tests/cli/relationships.rs` ready, blocked and plan golden tests, and the catalog and help tests of Task 6 Step 4 green.
- [ ] **Step 5:** Static gates; commit "feat(read): priority order for ready work and the plan"; publish; ledger; Task 7 checkpoint comment.

## Task 8: Documents And Skills (Design D-1 to D-5; R-18; Acceptance A10)

**Files:** see the File Map.

- [ ] **Step 1:** Write D-1 to D-4 as dated amendments, one line per paragraph, finding each site by its quoted text. Each says what the Cycle document's Contract clauses say, no more.
- [ ] **Step 2:** Write D-5 in `skills/`, then apply the same edits to `.agents/skills/` (the trees already differ, so edit, do not copy files), with one `json schema=ticket_create` and one `json schema=ticket_save` example carrying the fields, no `priority`, `queue` or `assignee` as a `metadata` example key, each new behaviour marked "on a build with ticket fields (Wave 07 Cycle 01)" with what an older build answers, and the note that `index rebuild` restores the fields after an older build has written to the data directory (decision 10), with polling-and-index's step 5 and finding-work's refresh sentence amended to match (design D-5).
- [ ] **Step 3:** Run `--test cli skills::skill_commands_are_catalogued`, then `skills::skill_json_examples_match_their_input_schema`, then `skills::readme_lists_every_skill_and_states_the_minimum_version`, each green.
- [ ] **Step 4:** Commit "docs: ticket fields in the RFCs and skills"; publish; ledger.

## Task 9: Gates, Review-Ready, Closure

- [ ] **Step 1:** `git fetch origin`; merge `origin/main` if it moved (Cycle 03); `git merge-tree --write-tree HEAD origin/main` reports no conflict.
- [ ] **Step 2:** Static gates. Expected: clean.
- [ ] **Step 3:** The fast tier, AGENTS.md's command as written, with `--no-fail-fast`, once; record the time. Then each SSH target Task 0 recorded, as `devenv shell -- cargo test --all-features --locked --test <target>`. A failure that passes alone and predates the branch is recorded as a known flake, not fixed here.
- [ ] **Step 4: Final review.** A fresh reviewer on the most capable model reviews the whole branch against the design; a fix wave follows if needed, and after it only the targets whose code or tests changed run again.
- [ ] **Step 5:** Update the Cycle document's Acceptance statuses through `manyhands-documents` (show, save, `item sync`) and the ledger. Add the review-ready comment (gates, tier and time, the SSH targets, the named edits applied) and save the ticket's status `review_ready` with `ticket save` (commit owned `ticket.md` edits first), as vh-4wqvr did; publish.
- [ ] **Step 6: After review approval only:** commit any owned edit to the ticket's `ticket.md`, save the status `done` with `ticket save`, publish with `item sync`, then run `ticket close --prepare` from the main checkout with the key loaded in ssh-agent, show the owner what will merge, publish and be removed, and `--confirm` after the owner's go-ahead. The close performs the merge. Then, with the owner's go-ahead, D-6 through `manyhands-documents`: tick Cycle 01's boxes in the Wave 07 document (merging main first, since Cycle 03 edits it), save, publish and promote it; set this Cycle's three documents' status to done; promote the three. Native CI runs after the merge, on main, only when the owner dispatches it.

## Plan Self-Review

| Acceptance / ruling / edit | Task |
| --- | --- |
| A1 | 1 |
| A2 | 2a (problems, their order), 2b (values, documents, stored checks) |
| A3 | 1 (E-2, E-3), 2b (the document row) |
| A4 | 4 (place, replay, the binding's refusals, create retry), 5 (CLI rows) |
| A5 | 4 |
| A6 | 2a (migration tests), 2b (E-12) |
| A7 | 6 |
| A8 | 7 |
| A9 | 2b (goldens, schema), 3 (human), 6 and 7 (help, E-11) |
| A10 | 8, 9 |
| R-1 to R-5 | 1 |
| R-6, R-10, R-20 | 2a |
| R-15, R-17, R-21 | 2b |
| R-16 | 3 |
| R-7, R-8, R-19 | 4 |
| R-9 | 5 |
| R-11 | 6 |
| R-13, R-14 | 7 |
| R-18 | 8 |
| R-22, R-23, R-24 | Global Constraints, 0, 9 |
| E-1 | 2a |
| E-2, E-3 | 1 |
| E-4 | 3 |
| E-5 | 7 |
| E-6, E-7, E-12, E-13 | 2b (E-7 also 7) |
| E-8 | 6 |
| E-9 | 2b (`ItemDto`), 4 (inputs) |
| E-10 | 4 |
| E-11 | 6, 7 |
| Decisions 6 to 10 | 7, 6, 6, 3, 8 |

Every new test names its file, its rows and its run command; every interface a later task uses is in an Interfaces block. The tasks run in the File Map's order; Task 6 needs only Task 2b's fields but follows Task 5 so that each task's tree is the one the next was planned against.
