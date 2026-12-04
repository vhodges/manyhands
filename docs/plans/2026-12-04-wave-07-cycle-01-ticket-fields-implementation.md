---
id: 01M91GF75ZJ25RDTCM4644PCZW
title: 'Wave 07 Cycle 01 Implementation Plan: Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 01 Implementation Plan: Ticket Fields

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give tickets `queue`, `priority` and `assignee`, which people set, and the worker record `worker` and `worker_since`: read as the relationship keys are read, owned by Manyhands, written by `ticket create` and `ticket save`, indexed, filtered with "any of" lists, ordering ready and blocked work and each batch of the plan, and shown by `ticket show`.

**Architecture:** A canonical reader (`src/canonical/fields.rs`) beside the relationship reader; the three fields people set travel as `TicketFieldsWrite` through the CLI, the binding (outside `options`, as the `metadata` patch does) and `apply_ticket_write_options`; five index columns through the item-read migration; a flattened `TicketFieldsDto` on `ItemDto`; `TicketFilter` with list conditions; the priority order applied at the read layer, with `TicketGraph` untouched.

**Tech Stack:** Rust, `serde_yaml` 0.9, `rusqlite`, clap 4, the repository's test support (`tests/support/`), golden fixtures.

**Spec:** [Cycle 01 design](2026-12-04-wave-07-cycle-01-ticket-fields-design.md), under the [Cycle document](../Cycles/wave-07-cycle-01-ticket-fields.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-04. Not independently reviewed. Nothing has been built or run.

## Global Constraints

**Precondition.** The owner has approved the three documents and the named test edits E-1 to E-10, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents, never use `git stash`, and never edit ticket, comment or ledger files.

**Where.** Every task runs in `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M91AKV7NSDNE44YMYNP7WHWW` on `manyhands/ticket/01M91AKV7NSDNE44YMYNP7WHWW`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session). The desktop compile check is `devenv shell -- cargo check --locked --features desktop-test-support --tests`, on its own.

**Registry.** Never run this branch's CLI or desktop against the owner's registry. Ticket operations run only from the up-to-date main checkout, `/home/vhodges/work/src/manyhands`, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Scope.** Library, CLI, schemas, goldens, the four RFCs, the two skills in both trees, the Wave 07 document, and the ledger. Under `src/desktop/` only the compile-level edits of design Part C item 8 and E-9. A step that seems to need anything else stops for the owner.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name, one filter per run: `devenv shell -- cargo test --locked --lib <module path>::<test> -- --exact` for a library unit test; `devenv shell -- cargo test --locked --test <target> <path>::<test> -- --exact` for an integration test; `devenv shell -- cargo test --locked --bin manyhands-cli <path>::<test> -- --exact` for a CLI unit test. Task 0 confirms each module path this plan names and the ledger records any correction. A run of zero tests is a failed step.
- Every new test is the cheapest layer that catches its regression (design, Testing). Variations are rows of one table. No SSH-harness case. No real waits.
- **Every new check fails first.** Each new test or row is run red once, before its code or against a stub, and the red run is recorded in the ledger. A row that pins unchanged behaviour is exempt and recorded as such.
- The local gate runs once, in Task 9: the fast tier of AGENTS.md with `--no-fail-fast`, then `mutation_remote` (the change reaches `src/repository/mutation/`), and `ticket_closure` too if any file under `src/repository/closure/` changed. After a fix wave only the targets whose code or tests changed run again.

**Test edits.** Only the design's E-1 to E-10, and the sites Task 0's greps list under E-8 and E-9. A further one is logged as E-11 onwards with its reason; an edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Goldens.** Regenerate only with `MANYHANDS_UPDATE_GOLDEN=1` on the one test that reads the file, then read the diff: the expected changes are the five new keys, TICKET_A's `priority` moving out of `unknown_metadata` (Task 2) and the order of a blocked list (Task 7). Anything else stops the task.

**Intermediate commits.** Every commit compiles and passes the static gates: a type, field or function is added in the task that first uses it from production code, and an exhaustive match gets its arms in the task that adds the variant.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9, and whenever main moves (Cycle 03 runs in parallel). Never rebase.

**Publish.** After each task's commit the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `git ls-remote origin refs/heads/manyhands/ticket/01M91AKV7NSDNE44YMYNP7WHWW`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 9, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-9h0d1 after Tasks 0, 2, 5 and 7 and at review-ready, each covering every task since the last: its commits, the tests that ran, the edits applied. From the main checkout: `devenv shell -- cargo run --locked --bin manyhands-cli -- comment add --repo /home/vhodges/work/src/manyhands --id 01M91AKV7NSDNE44YMYNP7WHWW --input <file outside the repository> --non-interactive --json --request-id <ULID>`. Commit any owned edits to the ticket worktree first: the comment publishes the branch.

## Review Focus

- A hand-written priority in a form YAML resolves (`+1`, `0x1`) reads as that integer, and one it does not (`"1"`, `01`, `1.0`) is a problem, never a silent zero. Rows in Task 1's table.
- A save that sets one field on a ticket whose other field is invalid keeps the invalid value as written (no silent correction). Task 5's `ticket_fields_are_set_cleared_and_kept`.
- A save with fields that stopped after its write completes on retry with the fields (the re-entry path vh-4wqvr's patch needed). Task 4's `a_retry_completes_a_fields_save_that_stopped_after_its_write`.
- A document with a `queue:` key keeps it as project-defined metadata, with no problem. A row of Task 2's test.
- A `--priority` value with trailing text, a sign or more than ten digits is a `usage_error`, not a silent truncation. Rows in Task 6's CLI table.

---

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md` | — |
| 1 | `src/canonical.rs` (module, re-exports, `FIELD_KEYS`), new `src/canonical/fields.rs` and `fields_tests.rs`, `src/canonical/metadata.rs` (`TICKET_KEYS`), `src/canonical/metadata_tests.rs` (E-2), `tests/cli/content.rs` (E-3) | 0 |
| 2 | `src/results.rs`, `src/results_tests.rs` (E-1), `src/repository/read/mod.rs`, `src/repository/discovery.rs`, `src/repository.rs` (`persist_context`, the problem writer), `src/repository/read/items.rs`, `src/repository/read/dto.rs`, `schemas/v1/item.schema.json`, `problem.schema.json`, `index_problem.schema.json`, `tests/read_items.rs` (A2, E-6), goldens (E-7), literal sites (E-9) | 1 |
| 3 | `src/bin/manyhands-cli/human.rs`, `human_tests.rs` (A9, E-4) | 2 |
| 4 | `src/repository.rs` (`TicketFieldsWrite`, `TicketWriteOptions`, `apply_ticket_write_options`), `src/repository/mutation/bind/ticket.rs`, `bind/mod.rs`, `digest_compat_tests.rs` (A5, E-10), `tests/local_authoring.rs`, `tests/mutation_replay/bindings.rs`, `reenter.rs`, `src/desktop/services/requests/build.rs`, literal sites (E-9) | 2 |
| 5 | `src/bin/manyhands-cli/authoring.rs`, `input.rs`, `schemas/input/v1/ticket_create.schema.json`, `ticket_save.schema.json`, `tests/cli/ticket_authoring.rs` (A4) | 4 |
| 6 | `src/repository/read/items.rs` (`TicketFilter`, `PresenceFilter`, `matches`), `items_tests.rs` (A7), `src/bin/manyhands-cli/catalog.rs`, `parse.rs`, `dispatch.rs`, `tests/cli/relationships.rs` (A7), the `TicketFilter` sites (E-8) | 2 |
| 7 | `src/repository/read/items.rs` (`ticket_priority_order`, `TicketOrder`, `list_tickets_ordered`), `graph.rs`, `dto.rs` (doc), `catalog.rs`, `dispatch.rs`, `tests/read_relationships.rs` (A8, E-5), `tests/cli/content.rs` (A8), blocked goldens (E-7) | 6 |
| 8 | `docs/RFC/canonical-content-and-comment-schema.md`, `repository-index-persistence-and-refresh.md`, `cli-contract.md`, `ticket-relationships-and-short-codes.md`, `skills/` and `.agents/skills/` `manyhands-tickets` and `manyhands-finding-work` (D-1 to D-5) | 7 |
| 9 | the Wave 07 document (D-6) at closure | 8 |

## Task 0: Preflight, References, Ledger

**Files:** create the ledger `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md` (sections: Baseline, Task log, Rulings made in execution, Test edits applied, Gate runs).

- [ ] **Step 1:** In the worktree, `git status` is clean; `git fetch origin && git merge origin/main` (never rebase); record the base SHA and the merge commit. Read `git show origin/main:AGENTS.md` and note any change to the Testing Strategy or the local gate.
- [ ] **Step 2:** Re-check every path, name and signature the design's Baseline Facts cite, by the quoted text; record each that moved.
- [ ] **Step 3:** List the E-8 sites: `grep -rn 'TicketFilter {' src tests` and keep those that set `status`, `ticket_type` or `project`. List the E-9 sites: `grep -rln 'ItemDto {\|StoredItem {\|ObservedItem {\|TicketCreateInput {\|TicketSaveInput {\|TicketWriteOptions {' src tests`, keeping literals (not `..` updates that already default the rest). Record both lists; a site under `src/repository/closure/` puts `ticket_closure` on Task 9's gate.
- [ ] **Step 4:** Confirm no other test asserts the order of more than one ready or blocked ticket (`grep -rn 'ticket_readiness\|ticket ready\|ticket blocked\|"ready"\|"blocked"' tests src/bin`), and that no test or skill uses `priority`, `queue`, `assignee`, `worker` or `worker_since` in a ticket `metadata` patch or `--metadata` filter. Record findings as E-11 onwards.
- [ ] **Step 5:** Confirm the module paths of the tests this plan names (`human_tests`, `items_tests`, `digest_compat_tests`, the `cli` and `mutation_replay` submodules) and record the exact filter strings.
- [ ] **Step 6:** Confirm `#[serde(flatten)]` on a `Serialize`-only struct writes its keys at the item's top level: a throwaway `#[test]` in a scratch module run once and deleted (not committed); record the result. If it fails, stop for the owner (R-15 changes).
- [ ] **Step 7:** Commit the ledger; push; post the Task 0 checkpoint comment.

## Task 1: The Reader And The Owned Keys (Design Parts A and B; R-1 to R-5; Acceptance A1, A3)

**Files:**
- Create: `src/canonical/fields.rs`, `src/canonical/fields_tests.rs`
- Modify: `src/canonical.rs` (declare `pub mod fields;` as `metadata` is; `pub use fields::{…}`; `pub const FIELD_KEYS` beside `RELATIONSHIP_KEYS`), `src/canonical/metadata.rs` (`TICKET_KEYS`)
- Test: `src/canonical/fields_tests.rs`, `src/canonical/metadata_tests.rs` (E-2), `tests/cli/content.rs` (E-3)

**Interfaces:**
- Produces: `canonical::FIELD_KEYS: [&str; 5]`, `canonical::PRIORITY_MAX: u32 = 2_147_483_647`, `canonical::TicketFields { queue: Option<String>, priority: Option<u32>, assignee: Option<String>, worker: Option<WorkerRecord>, problems: Vec<FieldProblemCode> }` (`Default`), `canonical::WorkerRecord { worker: String, since: OffsetDateTime }`, `canonical::FieldProblemCode { InvalidQueue, InvalidPriority, InvalidAssignee, InvalidWorker }` with `ALL: [Self; 4]`, `canonical::ticket_fields(&Ticket) -> TicketFields`, `canonical::is_valid_queue(&str) -> bool`, `canonical::is_valid_identity(&str) -> bool`, `canonical::is_valid_priority(u64) -> bool`.

- [ ] **Step 1: Write the failing table test** `each_form_of_each_field` in `fields_tests.rs`: each row is front matter text for a ticket and the expected `TicketFields`. Rows, at least: none of the keys (default, no problems); `queue: implementation`; `queue: ""` and `queue: "a\tb"` (`InvalidQueue`); `queue: 7` (`InvalidQueue`); `queue: null` (absent, no problem); `priority: 0`, `priority: 2147483647`, `priority: +1` and `priority: 0x1` (1); `priority: "1"`, `priority: 01`, `priority: 1.0`, `priority: true`, `priority: -1`, `priority: 2147483648` (`InvalidPriority`); `assignee: Ada Lovelace <ada@example.com>`; assignees without `@`, with two `@`, with no space before `<`, with a trailing space in the name, with an empty name, of 257 bytes (`InvalidAssignee`); `worker` and `worker_since: 2026-12-04T10:00:00Z` (a record); `worker` alone, `worker_since` alone, `worker_since: 2026-12-04T10:00:00+01:00`, `worker_since: tomorrow`, `worker: not-an-identity` with a good time (`InvalidWorker`, `worker: None`); all four bad at once (problems in the order queue, priority, assignee, worker). Each row also asserts that the ticket parsed (conforming) and that `ticket.unknown` is unchanged.
- [ ] **Step 2: Run it red:** `devenv shell -- cargo test --locked --lib canonical::fields::tests::each_form_of_each_field -- --exact` fails to compile or fails.
- [ ] **Step 3: Implement** the Interfaces above in `src/canonical/fields.rs` to design Part A items 3 to 5. `worker_since` uses the same rules as `parse_time` in `src/canonical.rs` (a YAML string, `Rfc3339`, offset UTC): expose a crate-private helper from `canonical.rs` rather than copying it.
- [ ] **Step 4: Run it green** (the Step 2 command).
- [ ] **Step 5: Owned keys.** Add the five keys to `TICKET_KEYS` (`[&str; 15]`) and update its doc comment. Apply E-2: rows in `owned_keys_are_the_ones_the_parser_takes_out` (each of the five is owned for a ticket; `queue` is not owned for a document) and in `a_patch_is_refused_at_its_first_bad_entry` (each of the five, for a ticket, is `OwnedKey`). Apply E-3: the five keys join the `usage_error` rows of `lists_filter_by_metadata_and_refuse_keys_they_never_hold`. Run each red before the constant changes and green after: `devenv shell -- cargo test --locked --lib canonical::metadata::tests::owned_keys_are_the_ones_the_parser_takes_out -- --exact`, the same for `a_patch_is_refused_at_its_first_bad_entry`, and `devenv shell -- cargo test --locked --test cli content::lists_filter_by_metadata_and_refuse_keys_they_never_hold -- --exact`.
- [ ] **Step 6:** Static gates; commit "feat(canonical): read ticket fields and own their keys"; push; ledger.

## Task 2: The Index And The Reads (Design Parts D and G items 1-2; R-6, R-10, R-15, R-17, R-20; Acceptance A2, A6, A9)

**Files:**
- Modify: `src/results.rs` (four `ProblemCode`s after `InvalidSlug`), `src/repository/read/mod.rs` (`From<FieldProblemCode> for ProblemCode`), `src/repository/discovery.rs` (`ObservedItem.fields`, `ITEM_READ_COLUMNS`, `UnknownMetadata::from_ticket`), `src/repository.rs` (`persist_context`, the problem rows), `src/repository/read/items.rs` (`StoredItem.fields`, `stored_items`, `StoredItem::observed`, the stored-code list, `remove_relationship_keys`, show, `same_indexed_metadata`), `src/repository/read/dto.rs` (`TicketFieldsDto`, `ItemDto.fields`), `schemas/v1/item.schema.json`, `problem.schema.json`, `index_problem.schema.json`
- Test: `tests/read_items.rs` (A2, E-6), `src/results_tests.rs` (E-1), goldens (E-7), literal sites (E-9)

**Interfaces:**
- Consumes: Task 1's `ticket_fields`, `TicketFields`, `FieldProblemCode`, `FIELD_KEYS`.
- Produces: `ProblemCode::{InvalidQueue, InvalidPriority, InvalidAssignee, InvalidWorker}` (`"invalid_queue"`/`"invalid-queue"` and so on, with design Part D item 5's guidance), `pub struct TicketFieldsDto { queue: Option<String>, priority: Option<u32>, assignee: Option<String>, worker: Option<String>, worker_since: Option<String> }` (`Default`, `Serialize`), `ItemDto { …, #[serde(flatten)] pub fields: TicketFieldsDto, … }` (after `team`), and `StoredItem`'s fields readable by the filter and the order (Tasks 6 and 7).

- [ ] **Step 1: Write the failing test** `a_bad_field_value_is_a_problem_on_a_readable_ticket` in `tests/read_items.rs`: a repository (copy the fixture setup of the nearest relationship-problem test in that file) with ticket A holding `queue: ""`, `priority: "1"`, `assignee: nobody` and `worker` without `worker_since`, ticket B holding valid values of all five, and a document holding `queue: q`. After a refresh: `list_tickets` and `show_item` give A with its ID, title and other fields, the five fields null, and `problems` ending with `invalid_queue`, `invalid_priority`, `invalid_assignee`, `invalid_worker` in that order, each with no detail; B with its five values (`worker_since` in `closure.closed_at`'s format) and no problems; neither ticket's `unknown_metadata` holding any of the five keys; the document's `unknown_metadata` holding `queue` and its `problems` empty.
- [ ] **Step 2: Run it red:** `devenv shell -- cargo test --locked --test read_items a_bad_field_value_is_a_problem_on_a_readable_ticket -- --exact`.
- [ ] **Step 3: Problem codes.** Add the four `ProblemCode`s, their mapping from `FieldProblemCode`, the stored-code list entries, and the names in both problem schemas; apply E-1. Run `devenv shell -- cargo test --locked --lib results::tests::problem_codes_have_unique_snake_case_strings_and_fixed_guidance -- --exact` and `…stored_problem_codes_map_to_the_registry -- --exact` green.
- [ ] **Step 4: Index.** `ObservedItem.fields`; the five `ITEM_READ_COLUMNS` entries; `persist_context` writes them (invalid as null, `worker_since` as `closed_at` is); the field problems written to `item_problems` after the relationship problems, `detail` NULL. `UnknownMetadata::from_ticket` and `remove_relationship_keys` also take out `FIELD_KEYS`.
- [ ] **Step 5: Reads.** `StoredItem.fields`, `stored_items`' select, `StoredItem::observed`; `TicketFieldsDto` and `ItemDto.fields` (with `fields: TicketFieldsDto::default()` at every E-9 literal, and in `bare_item`); lists set `fields` from the row and show from `ticket_fields(ticket)`; field problems follow relationship problems in `problems`; `same_indexed_metadata` compares `fields`. The item schema gains the five as required and nullable (`priority` `["integer", "null"]`, `minimum` 0).
- [ ] **Step 6: Run Step 1's test green.** Then the migration test `devenv shell -- cargo test --locked --lib repository::discovery::tests::index_without_item_read_schema -- --exact` (Task 0 confirms the path).
- [ ] **Step 7: E-6 and E-7.** Apply E-6 and run `devenv shell -- cargo test --locked --test read_items lists_carry_closed_by_and_unknown_metadata_and_open_no_item_file -- --exact`. Regenerate each golden through the one test that reads it, read every diff (Global Constraints, Goldens), and run that test again without the variable.
- [ ] **Step 8:** Desktop compile check; static gates; commit "feat(index): store and read ticket fields"; push; ledger; Task 2 checkpoint comment.

## Task 3: Human `show` (Design Part G item 3; R-16; Acceptance A9)

**Files:** Modify `src/bin/manyhands-cli/human.rs` (`item_show`); Test `src/bin/manyhands-cli/human_tests.rs`.

- [ ] **Step 1: Write the failing test** `ticket_show_prints_the_fields_after_team`: an `ItemDto` for a ticket with all five fields set and one metadata key prints, in order, `Team: …`, `Queue: implementation`, `Priority: 2`, `Assignee: Ada Lovelace <ada@example.com>`, `Worker: impl-1 <noreply@manyhands.invalid>`, `Worker since: <time>`, then `Metadata: …`; with no fields it prints `Queue: -`, `Priority: -`, `Assignee: -` and no `Worker` lines; a queue holding an escape character prints it escaped as `field` escapes today.
- [ ] **Step 2:** Run it red: `devenv shell -- cargo test --locked --bin manyhands-cli human::tests::ticket_show_prints_the_fields_after_team -- --exact` (path confirmed in Task 0).
- [ ] **Step 3:** Implement in `item_show` per design Part G item 3; apply E-4.
- [ ] **Step 4:** Run the new test and `content_show_escapes_metadata_but_preserves_requested_body_bytes` green.
- [ ] **Step 5:** Static gates; commit "feat(cli): show ticket fields"; push; ledger.

## Task 4: Library Writes (Design Part C items 1-5 and 8; R-7, R-8; Acceptance A4, A5)

**Files:**
- Modify: `src/repository.rs` (`TicketFieldsWrite`, `TicketWriteOptions.fields`, `RelationshipWrite`'s doc, `apply_ticket_write_options`), `src/repository/mutation/bind/ticket.rs` (inputs, binding field, `From` impls, `write_options`, `validate`, `fields`), `src/repository/mutation/bind/mod.rs` (`fields_field`), `src/desktop/services/requests/build.rs` (`fields: Default::default()`)
- Test: `src/repository/mutation/digest_compat_tests.rs` (A5, E-10), `tests/local_authoring.rs`, `tests/mutation_replay/bindings.rs`, `tests/mutation_replay/reenter.rs`, literal sites (E-9)

**Interfaces:**
- Consumes: Task 1's `is_valid_queue`, `is_valid_priority`, `is_valid_identity`.
- Produces: `pub struct TicketFieldsWrite { pub queue: RelationshipWrite<String>, pub priority: RelationshipWrite<u32>, pub assignee: RelationshipWrite<String> }` (`Default`), `TicketWriteOptions.fields: TicketFieldsWrite`, `TicketCreateInput.fields` and `TicketSaveInput.fields: TicketFieldsWrite`, `pub(crate) fn fields_field(builder: IntentDigestBuilder, fields: &TicketFieldsWrite) -> IntentDigestBuilder`.

- [ ] **Step 1: Write the failing tests.** `requests_with_fields_digest_each_only_when_present` (digest_compat_tests): a create and a save with default `fields` give the hex `requests_without_metadata_digest_as_before` pins; setting each of the three, clearing each on save, and a different value each give a digest unlike the others. `ticket_fields_keep_their_place_and_new_ones_follow` (local_authoring): a ticket file with `wave: '07'`, `priority: 3`, `cycle: '01'` saved with `priority` 1 and `queue` `implementation` writes `wave`, `priority: 1`, `cycle`, `queue` in that order before the struct fields, and a save clearing `priority` removes the line and leaves the rest. `a_finished_fields_request_replays_and_another_value_is_a_mismatch` (bindings): copy `a_finished_metadata_request_replays_its_stored_answer` and `the_same_request_with_another_metadata_patch_is_a_mismatch` with `fields` in place of the patch, in one test. `a_retry_completes_a_fields_save_that_stopped_after_its_write` (reenter): copy `a_retry_completes_a_metadata_save_that_stopped_after_its_write` with `fields`.
- [ ] **Step 2:** Run each red, by exact name (`--lib repository::mutation::digest_compat_tests::…`, `--test local_authoring …`, `--test mutation_replay bindings::…`, `--test mutation_replay reenter::…`).
- [ ] **Step 3: Implement** design Part C items 1 to 5: the type, `apply_ticket_write_options` (after `deps`, before the patch; queue, priority, assignee), the binding's own `fields` merged in `write_options()`, `validate()` (each `Set` checked; `Clear` on create refused; both `invalid_input`), `fields_field` called after `metadata_field`. Apply E-10 and the E-9 input literals; the desktop's `TicketSaveInput` gains `fields: Default::default()`.
- [ ] **Step 4:** Run Step 1's tests and `requests_without_metadata_digest_as_before` green (its hex unchanged).
- [ ] **Step 5:** Desktop compile check; static gates; commit "feat(mutation): write ticket fields"; push; ledger.

## Task 5: CLI Inputs (Design Part C items 6-7; R-9; Acceptance A4)

**Files:** Modify `src/bin/manyhands-cli/authoring.rs`, `src/bin/manyhands-cli/input.rs`, `schemas/input/v1/ticket_create.schema.json`, `ticket_save.schema.json`; Test `tests/cli/ticket_authoring.rs`.

**Interfaces:**
- Consumes: Task 4's `TicketFieldsWrite` and the input `fields`; Task 1's forms.
- Produces: `InputObject::optional_priority(&self, field: &'static str) -> Result<Option<u32>, InputError>` and `InputObject::tristate_priority(&self, field: &'static str) -> Result<RelationshipWrite<u32>, InputError>` (a JSON number `as_u64` reads and `is_valid_priority` accepts; otherwise `WrongType` naming "a whole number from 0 to 2147483647"); an input error that names a field whose text fails its form.

- [ ] **Step 1: Write the failing tests** with the `Tickets` helper (`Tickets::contract()`, `call`, `show`, `equal_values`, `checkpoint`). `ticket_fields_are_set_cleared_and_kept`: create with the three, `show` gives them; a save setting `queue` keeps the other two (`equal_values` over every other field); a save with `"priority": null` removes it; a ticket whose file has `assignee: nobody` (written into the fixture before the save) keeps it as written after a save that sets only `queue`, and still lists `invalid_assignee`. `ticket_field_inputs_are_refused`: a table of inputs, each answering `invalid_input` with exit 2 and the file unchanged: `queue` `""`, `queue` with a control character, `priority` `"1"`, `1.5`, `-1`, `2147483648`, `assignee` `"nobody"`, `"queue": null` and `"priority": null` on create, `worker` and `worker_since` on create and on save.
- [ ] **Step 2:** Run each red: `devenv shell -- cargo test --locked --test cli ticket_authoring::<name> -- --exact`.
- [ ] **Step 3: Implement** design Part C items 6 and 7.
- [ ] **Step 4:** Run them green, and `input_schemas::every_input_schema_uses_only_the_checked_keywords_and_is_closed` and `input_schemas::every_example_input_validates_against_its_schema`.
- [ ] **Step 5:** Static gates; commit "feat(cli): ticket field inputs"; push; ledger; Task 5 checkpoint comment.

## Task 6: Filters (Design Part E; R-11, R-12; Acceptance A7)

**Files:** Modify `src/repository/read/items.rs` (`TicketFilter`, `PresenceFilter`, `matches`), `src/bin/manyhands-cli/catalog.rs` (options, `OptionSpec.repeatable`), `parse.rs` (`Append` from the marker, the usage errors), `dispatch.rs` (`ticket_filter`); Test `src/repository/read/items_tests.rs`, `tests/cli/relationships.rs`, the E-8 sites.

**Interfaces:**
- Consumes: Task 2's `StoredItem` fields.
- Produces: design Part E's `TicketFilter` and `pub enum PresenceFilter { Any, AnyOf(Vec<String>), Absent }`, exported where `TicketFilter` is.

- [ ] **Step 1: Write the failing tests.** `field_filters_match_any_of_within_and_all_across` (items_tests, over `StoredItem` rows built as the file's other filter tests build them): rows for one value, two values ("any of"), two flags together ("and"), `team`, `priority`, `PresenceFilter::Absent` on `queue` and `assignee`, `AnyOf(vec![])` matching nothing, a ticket whose queue was invalid counting as absent, a document never matching a non-empty `ticket_type` list, case-sensitive comparison. `repeated_field_flags_and_their_usage_errors` (tests/cli/relationships.rs): for each of `ticket list`, `ready`, `blocked` and `plan`, `--status a --status b` returns tickets of either status, `--team`, `--queue`, `--assignee`, `--priority` and `--no-queue` each select as the library does; `usage_error` (exit 2) for `--queue x --no-queue`, `--assignee x --no-assignee`, `--priority 1x`, `--priority -1`, `--priority 2147483648` and `--priority 12345678901`.
- [ ] **Step 2:** Run each red.
- [ ] **Step 3: Implement** design Part E. Apply E-8 at the Task 0 sites. `--slug` and `--closure` stay single-valued.
- [ ] **Step 4:** Run Step 1's tests and each E-8 test green, and `parse::tests::repeated_flags_and_values_keep_the_last_value` (unchanged).
- [ ] **Step 5:** Desktop compile check (the desktop's `TicketFilter::default()` sites); static gates; commit "feat(read): ticket field filters"; push; ledger.

## Task 7: Order (Design Part F; R-13, R-14; Acceptance A8)

**Files:** Modify `src/repository/read/items.rs` (`ticket_priority_order`, `TicketOrder`, `list_tickets_ordered`), `src/repository/read/graph.rs` (`Tickets::list_by_priority`, `ticket_readiness`, `ticket_plan`, the doc comments), `src/repository/read/dto.rs` (doc), `src/bin/manyhands-cli/catalog.rs` (`--order`), `dispatch.rs`; Test `tests/read_relationships.rs` (A8, E-5), `tests/cli/content.rs` (A8), blocked goldens (E-7).

**Interfaces:**
- Produces: `pub enum TicketOrder { #[default] Changed, Priority }`; `pub fn list_tickets_ordered(&self, repo: &ResolvedRepository, filter: &TicketFilter, order: TicketOrder) -> Result<ItemListDto, ReadError>`; `list_tickets` unchanged in signature and behaviour.

- [ ] **Step 1: Write the failing tests.** `ready_blocked_and_plan_batches_go_by_priority_then_id` (read_relationships): tickets created in ID order A < B < C < D with no priorities, touched so that their activity order is D, C, B, A, give `ticket_readiness` A, B, C, D (oldest first); with `priority` C 0, A 5 and none on B and D, they give C, A, B, D; the same for a blocked set; a plan batch holding A to D in that order of priorities lists C, A, B, D with its batch number unchanged, and the critical path is as before. `ticket_list_order_priority_and_changed` (tests/cli/content.rs): `ticket list --order priority` lists by priority then ID, `--order changed` and no `--order` give today's order, and a nonconforming entry follows the tickets in both.
- [ ] **Step 2:** Run each red.
- [ ] **Step 3: Implement** design Part F; apply E-5; regenerate `ticket_blocked.json` and `cli_ticket_blocked.json` only if their tests fail, reading the diff.
- [ ] **Step 4:** Run Step 1's tests, E-5's test, and `ticket_ready_matches_its_schema_and_golden`, `ticket_blocked_matches_its_schema_and_golden`, `ticket_plan_matches_its_schema_and_golden` green.
- [ ] **Step 5:** Static gates; commit "feat(read): priority order for ready work and the plan"; push; ledger; Task 7 checkpoint comment.

## Task 8: Documents And Skills (Design D-1 to D-5; R-18; Acceptance A10)

**Files:** the four RFCs and both skill trees' `manyhands-tickets/SKILL.md` and `manyhands-finding-work/SKILL.md`.

- [ ] **Step 1:** Write D-1 to D-4 as dated amendments, one line per paragraph, finding each site by its quoted text. Each says what the Cycle document's Contract clauses say, no more.
- [ ] **Step 2:** Write D-5 in `skills/` and copy the same text into `.agents/skills/`, with one `json schema=ticket_create` and one `json schema=ticket_save` example carrying the fields (no `priority`, `queue` or `assignee` as a `metadata` example key).
- [ ] **Step 3:** Run `devenv shell -- cargo test --locked --test cli skills::skill_commands_are_catalogued -- --exact`, then `skills::skill_json_examples_match_their_input_schema`, then `skills::readme_lists_every_skill_and_states_the_minimum_version`, each green.
- [ ] **Step 4:** Commit "docs: ticket fields in the RFCs and skills"; push; ledger.

## Task 9: Gates, Review-Ready, Closure

- [ ] **Step 1:** `git fetch origin`; merge `origin/main` if it moved (Cycle 03); `git merge-tree --write-tree HEAD origin/main` reports no conflict.
- [ ] **Step 2:** Static gates.
- [ ] **Step 3:** The fast tier of AGENTS.md with `--no-fail-fast`, once; then `devenv shell -- cargo test --all-features --locked --test mutation_remote`, and `--test ticket_closure` if Task 0 recorded a site under `src/repository/closure/`. A failure that passes alone and predates the branch is recorded as a known flake, not fixed here.
- [ ] **Step 4:** Final review of the whole branch by a fresh reviewer on the most capable model; fix wave; rerun only the targets whose code or tests changed.
- [ ] **Step 5:** Tick the Wave 07 document's Cycle 01 boxes for what landed (D-6); update the Cycle document's acceptance statuses; commit; push; post the review-ready comment and set the ticket's status to `review` with `ticket save` from the main checkout (commit owned `ticket.md` edits first), as vh-4wqvr did.
- [ ] **Step 6:** After the owner's review approval only: set the resolution status (`done`, as earlier Cycles), tick the last box, then `ticket close` from the main checkout (`--prepare`, show the preview, confirm on the owner's word). The close merges the branch and removes the worktree.

## Plan Self-Review

| Acceptance / ruling | Task |
| --- | --- |
| A1 | 1 |
| A2 | 2 |
| A3 | 1 (E-2, E-3), 2 (the document row) |
| A4 | 4 (place, re-entry), 5 (CLI rows) |
| A5 | 4 |
| A6 | 2 (the migration test) |
| A7 | 6 |
| A8 | 7 |
| A9 | 2 (goldens, schema), 3 (human) |
| A10 | 8, 9 |
| R-1 to R-5 | 1 |
| R-6, R-10, R-15, R-17, R-20 | 2 |
| R-16 | 3 |
| R-7, R-8, R-19 | 4 |
| R-9 | 5 |
| R-11, R-12 | 6 |
| R-13, R-14 | 7 |
| R-18 | 8 |
| E-1, E-6, E-7, E-9 | 2 (E-9 also 4) |
| E-2, E-3 | 1 |
| E-4 | 3 |
| E-5 | 7 |
| E-8 | 6 |
| E-10 | 4 |

Every new test names its file, its rows and its run command; every interface a later task uses is in an Interfaces block. Tasks 6 and 4 both depend only on Task 2 and could run in either order; the file map runs them 4 then 6 so that the CLI's input task (5) follows the library writes directly.
