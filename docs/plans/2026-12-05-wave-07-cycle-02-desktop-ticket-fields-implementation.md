---
id: 01M94604BQ1RD3TZBA1HVTZFFN
title: 'Wave 07 Cycle 02 Implementation Plan: Desktop Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 02 Implementation Plan: Desktop Ticket Fields

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the desktop Cycle 01's ticket fields: Queue, Priority and Assignee rows in the ticket details, edited and checked, with suggestions; Worker and Since read-only; chips; queue and assignee filters in the list; and drafts that carry the three, in draft file version 2.

**Architecture:** The three fields join the library's `DraftFields::Ticket`, which the sheet's session, dirty tracking, restore, comparison and review already work on, so each of those carries them; the draft file moves to version 2 and still reads version 1 (Part A). The sheet's model gains the fields, a priority parser, the checks and the suggestion sources (Part B); a save sends Cycle 01's `TicketFieldsWrite` with only what changed (Part C). The rows, chips and filters are view work over that model (Parts D to F).

**Tech Stack:** Rust, GPUI through `gpui_kit::*`, the desktop's test shell and fixtures, serde for the draft file.

**Spec:** [Cycle 02 design](2026-12-05-wave-07-cycle-02-desktop-ticket-fields-design.md) (revision 1), under the [Cycle document](../Cycles/wave-07-cycle-02-desktop-ticket-fields.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, 2026-12-05, revision 1. Not yet reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits E-1 to E-10, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AKXWABH7V40A19JQ0ZV8E` on `manyhands/ticket/01M91AKXWABH7V40A19JQ0ZV8E`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session), and the orchestrator tells the Cycle 04 session before each cargo run, as the two sessions agreed. Desktop compile checks run as `devenv shell -- cargo check --locked --features desktop-test-support --tests`, on their own.

**Registry.** Never run this branch's desktop or CLI against the owner's registry. Ticket operations run only from the main checkout, with the CLI built from main.

**Scope.** Tasks 1 to 6 change only `src/drafts/`, `src/desktop/`, `tests/drafts/`, `tests/fixtures/drafts/` and the ledger. Task 7 changes only the documents of design D-1 to D-3. No other library, CLI, schema or golden change. A step that seems to need one stops for the owner.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name. Desktop: `devenv shell -- cargo test --locked --features desktop-test-support --bin manyhands desktop::<module path>::<test> -- --exact`. Library unit: `devenv shell -- cargo test --locked --lib drafts::<module>::tests::<test> -- --exact`. Drafts target: `devenv shell -- cargo test --locked --test drafts <module>::<test> -- --exact`. Cargo takes one filter per run, so each test is its own run. Task 0 confirms every module path this plan names.
- Every run must report more than zero tests run. A run of zero is a failed step.
- New desktop test files are declared as `#[cfg(all(test, feature = "desktop-test-support"))] #[path = "…_tests.rs"] mod tests;` beside the module they test, as the neighbouring modules do.
- Desktop tests test behaviour: model state, actions, enablement, navigation and what a service or the repository receives. Nothing asserts icons, colours, widths, layout or that a view renders. Each new test sits at the cheapest layer: a model table first; a shell test only for what crosses the view (the sheet's save, the menus, the chips' focus). Variations go in one table per function.
- No real waits.
- The fast tier runs once, in Task 8, with `--no-fail-fast`; after a fix wave only the targets whose code or tests changed run again. No SSH-tier target runs: no path in AGENTS.md's SSH table changes.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger.

**Test edits.** Only the design's named edits E-1 to E-10 and those Task 0's sweep finds, under the owner's test-edit approval, each logged as E-11 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates: a field or variant is added in the task that first uses it from production code (a field with no reader fails `clippy -D warnings`), and an enum's exhaustive matches get their arms in the task that adds the variant.

**Code rules.** GPUI only through `gpui_kit::*`, never a glob import. New copy is a `pub(crate) const` in the module that owns its neighbours' copy (`model/edit/fields.rs` for the sheet's messages, `view/tickets/filter_bar.rs` for the menus), never inline. Field values are user text: nothing that holds them derives `Debug`, as `model/edit/fields.rs` says.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 8, and whenever main moves. Never rebase.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD:manyhands/ticket/01M91AKXWABH7V40A19JQ0ZV8E`) and checks that `HEAD` equals the remote ticket branch.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 8, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-s86v0 after Tasks 0, 3 and 6 and at review-ready. Each covers every task since the last one: its commits, the tests that ran, the red runs, the rulings and the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AKXWABH7V40A19JQ0ZV8E --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- A field the person did not change is never sent, so a file's invalid value survives a save of something else (`MH-FIELD-005`). Task 3's table and Task 4's view test pin it.
- A draft written before this Cycle (version 1) restores with the three absent and is next written as version 2; a newer file is left as it is. Task 1 pins it.
- A priority typed as `01`, ` 1` or `+1` is refused with its message, never saved as another number, and a saved priority leaves the tab's base verified. Tasks 2 and 4 pin it.
- A ticket whose file holds an invalid queue or assignee shows empty with the note, and No queue and Unassigned list it. Tasks 4 and 6 pin it.
- A chosen queue or assignee that no loaded ticket holds any more stays in its menu, so it can be unchosen, and Clear filters resets both menus. Task 6 pins it.

---

## File Map And Dependency Order

Desktop paths are under `src/desktop/`.

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger | — |
| 1 | `src/drafts/schema.rs`, `src/drafts/compare.rs`, `src/drafts/export.rs`, their `*_tests.rs`, `tests/drafts/format.rs`, `tests/drafts/access.rs`, `tests/fixtures/drafts/` (`v2-*` new, `v3-ticket.json`), `model/review.rs`, `view/draft_comparison.rs`, `view/drafts_tests.rs`, every `DraftFields::Ticket` literal (E-1) | 0 |
| 2 | `model/edit/fields.rs`, a new `model/edit/fields_tests.rs`, `model/tickets.rs` (`TicketRow.queue`), `view/item/sheet/fields.rs` (`ids`'s arms) | 1 |
| 3 | `model/drafts/save.rs`, `model/drafts/create.rs`, `services/requests.rs`, `services/requests/build.rs`, `model/drafts/save_tests.rs` (E-9), the create model tests, every `Intent::TicketSave`/`TicketCreate` literal (E-1) | 2 |
| 4 | `view/item/sheet/ticket.rs`, `view/item/sheet/fields.rs`, `view/item/sheet/fields_tests.rs` (E-10), `view/item/sheet_tests.rs`, `model/edit/fields.rs` and its tests (`add_identities`, `FILE_VALUE_NOT_VALID`), `model/tickets.rs` (`TicketRow.assignee`, `.closed_by`), `view/item/chips.rs` (the four `ChipField`s the rows need) | 3 |
| 5 | `view/item/chips.rs` (`chips()`), `view/item/header_tests.rs` | 4 |
| 6 | `model/tickets.rs` (`FieldChoice`, `TicketQuery`), `model/ticket_view.rs`, `view/workspace/lists.rs`, `view/tickets/filter_bar.rs`, `model/ticket_view_tests.rs`, `model/tickets_tests.rs`, `view/tickets_tests.rs` | 4 |
| 7 | `docs/RFC/desktop-information-architecture-and-editor.md`, `docs/plans/2026-10-24-wave-03-desktop-03-rich-text-and-source-authoring-design.md`, `docs/RFC/implementation-queues.md` | 6 |
| 8 | — | 7 |

## Task 0: Preflight, References, Ledger

**Files:** create the ledger `docs/plans/2026-12-05-wave-07-cycle-02-desktop-ticket-fields-execution.md` (sections: Baseline, Task log, Rulings made in execution, Test edits applied, Gate runs).

- [ ] **Step 1:** In the worktree, `git status` is clean; `git fetch origin && git merge origin/main` (never rebase); record the base SHA and the merge commit. Read `git show origin/main:AGENTS.md` and note any change to the Testing Strategy or the local gate. Check that no branch has since landed a change under `src/drafts/` or the desktop's ticket views (Cycle 04, vh-j39te).
- [ ] **Step 2:** Re-check every path, name and signature the design's Baseline Facts cite, by the quoted text; record each that moved.
- [ ] **Step 3:** List the E-1 sites: `grep -rn 'DraftFields::Ticket {\|Intent::TicketSave {\|Intent::TicketCreate {\|TicketRow {' src tests`, keeping the struct literals and the patterns without `..`; record each by file and line, and which are production code. Sweep for tests that pin what this Cycle changes beyond E-2 to E-10: the version or the "newer" fixture (`grep -rn 'version\|v2-ticket\|NewerFormat' tests/drafts src/drafts src/desktop --include=*tests*`), the comparison's field list, the export's keys, the sheet's row list, `ChipField::FIELDS`, the filter bar's controls and tab order (`keyboard_tests.rs`, `tickets_tests.rs`, `dock_tests/state.rs`). Record each further edit as E-11 onwards.
- [ ] **Step 4:** Confirm the module paths and filter strings of every test this plan names (`drafts::schema::tests`, `drafts::compare::tests`, `drafts::export::tests`, the `drafts` target's `format` and `access` modules, `desktop::model::…`, `desktop::view::…`), and record them.
- [ ] **Step 5:** Confirm the approval notes were left (vh-j39te; Cycle 04 vh-r0fxr). Save the ticket's status `in_progress` with `ticket save` from the main checkout (commit owned `ticket.md` edits first).
- [ ] **Step 6:** Commit the ledger; publish; post the Task 0 checkpoint comment.

## Task 1: The Draft (Design Part A; R-1 to R-3; Acceptance A7)

**Files:** see the File Map.

**Interfaces:**
- Produces: `DraftFields::Ticket { title, ticket_type, status, project, team, queue: Option<String>, priority: Option<String>, assignee: Option<String>, deps, parent, body }`; draft file `VERSION = 2` with `queue`, `priority`, `assignee` in a ticket's fields; `compare::Field::{Queue, Priority, Assignee}` after `Team`, eleven in `FIELDS`.

- [ ] **Step 1: Fixtures.** Apply E-3: rename `tests/fixtures/drafts/v2-ticket.json` to `v3-ticket.json` and set `"version": 3`. Create `v2-document.json` and `v2-comment.json` as `v1-document.json` and `v1-comment.json` with `"version": 2`, and `v2-ticket.json` as `v1-ticket.json` with `"version": 2`, `"queue": null`, `"priority": null`, `"assignee": null` in `base.fields`, and `"assignee": "Ada Lovelace <ada@example.com>"`, `"priority": "2"`, `"queue": "implementation"` in `current`, keys in the sorted order `encode` writes.
- [ ] **Step 2: Write the failing tests.** In `tests/drafts/format.rs`: apply E-2 and E-4; add `version_1_files_are_read_and_written_as_version_2`: each `v1-*` file decodes; the document and the comment encode to exactly their `v2-*` bytes; the ticket decodes with `queue`, `priority` and `assignee` `None` in `base.fields` and `current`, and its encoding decodes again to the same draft and holds `"version": 2`. In `tests/drafts/access.rs` apply E-5. In `src/drafts/schema_tests.rs` add `a_ticket_draft_keeps_its_queue_priority_and_assignee`: a draft with `queue: Some("implementation")`, `priority: Some("01")` (text kept as typed) and `assignee: Some("Ada Lovelace <ada@example.com>")` round-trips through `encode` and `decode`. In `src/drafts/compare_tests.rs` apply E-8 and add rows to `each_change_is_told_apart_per_field`'s neighbour or a new table `each_new_field_is_compared`: queue changed by mine, priority by theirs, assignee by both the same. Add `the_fields_of_an_item_include_its_queue_priority_and_assignee`: `DraftFields::of` an item with `fields.queue`, `fields.priority: Some(7)`, `fields.assignee` gives them, `priority` as `"7"`; with all `None` gives `None`s. In `src/drafts/export_tests.rs` apply E-7 and add `export_writes_a_valid_priority_as_a_number_and_an_invalid_one_as_text`. In `view/drafts_tests.rs` apply E-6.
- [ ] **Step 3: Run each red** by exact name (they fail to compile or fail).
- [ ] **Step 4: Implement** design Part A items 1 to 6 in `src/drafts/`. `decode` reads versions 1 and 2 with `FileFields`; a version above `VERSION` stays `NewerFormat`, any other `Damaged`.
- [ ] **Step 5: The desktop's exhaustive sites** (design Part A item 7): `model/review.rs` (`normalized` compares and normalizes the three as `project`; `take` copies them for `Field::Queue`, `Field::Priority`, `Field::Assignee`), `view/draft_comparison.rs` (`field_name`, `field_value`, `NAMED` with the three after `Team`). Apply E-1 to every `DraftFields::Ticket` literal and exhaustive pattern in production and tests (absent values).
- [ ] **Step 6: Run green** each Step 2 test, then `desktop::view::item::draft_tests::restore_attaches_the_draft_and_writes_nothing_to_the_repository`, whose restore path the change reaches.
- [ ] **Step 7:** `devenv shell -- cargo check --locked --features desktop-test-support --tests`; static gates; commit "feat(drafts): carry queue, priority and assignee in draft file version 2"; publish; ledger.

## Task 2: The Sheet's Fields (Design Part B; R-4 to R-6; Acceptance A2, A4)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 1's `DraftFields::Ticket` fields.
- Produces: `Field::{Queue, Priority, Assignee}`; `priority_of(&str) -> Option<u32>`; `invalid_message(&DraftFields, Field) -> Option<&'static str>`; `QUEUE_NOT_VALID`, `PRIORITY_NOT_VALID`, `ASSIGNEE_NOT_VALID` (exact copy in design Part B item 4); `missing` with the invalid messages after the required ones; `Suggestions`' queue and assignee sets, with `of_open_rows` adding queues; `TicketRow { …, queue: Option<String> }`. Items with no production reader before Task 4 (`add_identities`, `FILE_VALUE_NOT_VALID`, `TicketRow.assignee` and `.closed_by`) land in Task 4.

- [ ] **Step 1: Write the failing tests** in a new `model/edit/fields_tests.rs`:
  - `a_priority_is_written_one_way`: one table of `priority_of`: `"0"` → 0, `"7"` → 7, `"2147483647"` → 2147483647; `""`, `"01"`, `"00"`, `"+1"`, `"-1"`, `" 1"`, `"1 "`, `"1.0"`, `"2147483648"`, `"99999999999"`, `"abc"`, `"١"` (a non-ASCII digit) → `None`.
  - `each_new_field_is_read_written_and_checked`: one table over Queue, Priority and Assignee: `with_value` stores the text exactly and `""` as absent; `value` reads absent as `""`; `invalid_message` gives `None` for an absent or valid value, `QUEUE_NOT_VALID` for `"a\tb"`, `PRIORITY_NOT_VALID` for `"01"`, `ASSIGNEE_NOT_VALID` for `"Ada"` and `"Ada <ada>"`.
  - `the_save_gate_names_a_missing_field_before_an_invalid_one`: `missing` gives `TICKET_NEEDS_TYPE` for an empty type with an invalid priority, `PRIORITY_NOT_VALID` once the type is filled, `ASSIGNEE_NOT_VALID` for a valid priority and an invalid assignee, `None` for all valid.
  - `queues_are_suggested_from_open_tickets`: `Suggestions::of_open_rows` over rows (an open row with queue `q1`, a closing one with `q2`, a closed one with `q3`) offers `q1` and `q2` for Queue; `add(Field::Assignee, Some("not an identity"))` adds nothing and a valid identity is offered; Priority offers nothing.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part B items 1 to 5 and item 6 but for `add_identities`, and `TicketRow.queue` in `from_item` (design Part D item 6). Give `ids` its three arms (design Part D item 3) so the view compiles; nothing draws the new fields yet.
- [ ] **Step 4: Run green**, and `desktop::view::item::sheet::fields_tests::a_closing_ticket_s_values_are_suggested_and_a_closed_ticket_s_are_not` and `desktop::model::tickets_tests::rows_are_made_from_the_librarys_entries` (E-1 only).
- [ ] **Step 5:** Static gates; commit "feat(desktop): the ticket fields in the sheet's model"; publish; ledger.

## Task 3: Writes (Design Part C; R-7; Acceptance A3)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 2's `priority_of`.
- Produces: `Intent::TicketSave { …, fields: TicketFieldsWrite }`, `Intent::TicketCreate { …, fields: TicketFieldsWrite }`; `fields_write(mine: &DraftFields, base: Option<&DraftFields>) -> Option<TicketFieldsWrite>` in `model/drafts/save.rs`.

- [ ] **Step 1: Write the failing tests.** In `model/drafts/save_tests.rs`, `fields_write_sends_only_what_changed`, one table: base and mine equal (all three `Unchanged`); queue changed (`Set`); assignee emptied (`Clear`); priority `"3"` to `"4"` (`Set(4)`); base and mine both `None`, as for a file's invalid value (`Unchanged`); a create with queue and priority (`Set`, `Set(2)`, assignee `Unchanged`); a create with none (default); mine's priority `"x"` (`None`); a document's fields (default). Apply E-9. Add `a_ticket_save_and_create_carry_the_fields_write`: `save_intent` and `create_intent` give `Intent`s whose `fields` is `fields_write`'s. Add `a_new_ticket_shows_its_queue_priority_and_assignee`: `shown_new_item` of a draft with the three gives `item.fields` with them, priority as a number, worker `None`.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part C items 1 to 4: the `fields` member of both intents, `fields_write`, its use in `save_intent` and `create_intent`, `Intent::build` passing `fields` to both inputs, `shown_new_item`. Apply E-1 to every `Intent::TicketSave` and `Intent::TicketCreate` literal and exhaustive pattern (`TicketFieldsWrite::default()`).
- [ ] **Step 4: Run green**, and the request tests E-1 touched in `services/requests_tests.rs`, by name.
- [ ] **Step 5:** Static gates; commit "feat(desktop): saves and creates send the ticket fields that changed"; publish; ledger; Task 3 checkpoint comment (Tasks 1 to 3).

## Task 4: The Sheet's Rows (Design Part D; R-8, R-10; Acceptance A1 to A4)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces: rows `sheet-queue`, `sheet-priority`, `sheet-assignee`, `sheet-worker`, `sheet-since`; value ids `item-queue`, `item-priority`, `item-assignee`, `item-worker`, `item-since`; control ids per design Part D item 3; notes `sheet-<field>-file-problem`; `FILE_VALUE_NOT_VALID` (design Part B item 7); `Suggestions::add_identities(rows)`; `TicketRow { …, assignee: Option<String>, closed_by: Option<String> }`; `ChipField::{Queue, Priority, Assignee, Worker}` (variants, `key`, `id`, `FIELDS` entries and `field_of`, used by the rows' focus, with no chip drawn yet).

- [ ] **Step 1: Write the failing tests.** In `model/edit/fields_tests.rs`, `identities_are_suggested_from_every_ticket`: `add_identities` over rows with an assignee on an open row, an assignee on a closed row, a closer, and an invalid assignee text offers the three valid identities, sorted, for Assignee. Then the view tests (copy the setup of `each_named_control_edits_its_field_and_marks_the_tab_dirty` and `an_emptied_project_is_saved_as_absent` in `view/item/sheet/fields_tests.rs`; apply E-10):
  - `each_new_field_is_set_and_cleared_through_the_sheet`: for Queue, Priority and Assignee in turn, type a valid value, save, and find it in the committed file (`priority: 3` as an integer); then empty it, save, and find no such key.
  - `an_invalid_priority_or_assignee_blocks_the_save`: type `01` in Priority: the field's message is `PRIORITY_NOT_VALID`, Save is disabled with it as the reason, `secondary-s` saves nothing (the committed file unchanged); the same for `Ada` in Assignee with `ASSIGNEE_NOT_VALID`; fixing the value enables Save.
  - `a_files_invalid_assignee_is_kept_until_replaced`: a ticket committed with `assignee: nobody`: the Assignee row is empty and `sheet-assignee-file-problem` says `FILE_VALUE_NOT_VALID`; editing the Title and saving leaves `assignee: nobody` in the committed file; typing a valid assignee and saving replaces it.
  - `queue_and_assignee_suggestions_come_from_tickets_and_comments`: loaded tickets with queues and assignees, a closed ticket with a closer, and a comment on the edited ticket by `Grace Hopper <grace@example.com>`: focus in Queue offers the open tickets' queues; focus in Assignee offers the assignees, the closer and the comment's author; choosing one fills the field.
  - `a_saved_priority_leaves_the_base_verified`: type `5` in Priority and save; the session's base then holds an observation; change the Title and save again: the new title is committed.
  - `a_new_ticket_is_created_with_its_fields`: create a ticket, set the three in its sheet, save: the committed file holds them.
  In `view/item/sheet_tests.rs`, `the_ticket_fields_and_the_worker_record_are_shown`: a ticket with the three and `worker`/`worker_since`: the rows' values, Worker and Since read-only (no control while editing); a ticket without a worker record: no `sheet-worker` or `sheet-since`.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part D items 1 to 6: the row constants, `ticket_rows`' table and the Worker and Since rows, `field_of`, `control_row`'s message, the file-problem note, `take_loaded_tickets`' new sources, `add_identities` and `TicketRow.assignee` and `.closed_by`. Add `ChipField::{Queue, Priority, Assignee, Worker}` to `chips.rs` (`key`, `id`, `FIELDS` after `Team`) for the rows' focus; Task 5 draws their chips.
- [ ] **Step 4: Run green**, and `desktop::view::item::sheet_tests::ticket_details_show_every_row_of_the_design`, `desktop::view::item::sheet::fields_tests::each_named_control_edits_its_field_and_marks_the_tab_dirty` and `desktop::view::item::sheet::fields_tests::an_empty_required_field_shows_its_message_and_save_is_disabled`, unchanged.
- [ ] **Step 5:** Static gates; commit "feat(desktop): queue, priority, assignee and the worker record in the ticket details"; publish; ledger.

## Task 5: Chips (Design Part E; decision 1; Acceptance A5)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 4's `ChipField::{Queue, Priority, Assignee, Worker}` and the rows' focus.
- Produces: `chips()` drawing the four.

- [ ] **Step 1: Write the failing tests** in `view/item/header_tests.rs` (copy `ticket_chips_show_type_status_project_team_and_parent`'s setup): `the_ticket_field_chips_show_when_present`: a ticket with the three and a worker record shows `chip-queue` "Queue implementation", `chip-priority` "Priority 2", `chip-assignee` "Assignee Ada Lovelace", `chip-worker` "Worker <the worker's name>", after `chip-team` and before `chip-parent`; a ticket without them shows none of the four. `each_field_chip_opens_the_details_on_its_row`: each of the four opens the sheet with its row's control (while editing) or row (while viewing) focused, by click and by keyboard, as in `each_chip_and_all_details_open_the_sheet_and_focus_its_field`.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part E item 2: `chips()`'s four pushes.
- [ ] **Step 4: Run green**, and `desktop::view::item::header_tests::ticket_chips_show_type_status_project_team_and_parent` and `desktop::view::item::sheet_tests::each_chip_and_all_details_open_the_sheet_and_focus_its_field`, unchanged.
- [ ] **Step 5:** Static gates; commit "feat(desktop): chips for queue, priority, assignee and worker"; publish; ledger.

## Task 6: The List's Filters (Design Part F; R-9; decision 2; Acceptance A6)

**Files:** see the File Map.

**Interfaces:**
- Consumes: `TicketRow.queue` (Task 2) and `.assignee` (Task 4).
- Produces: `FieldChoice { Any, Value(String), Absent }` with `admits`; `TicketQuery { …, queue: FieldChoice, assignee: FieldChoice }`; `filter_values(rows, value, chosen) -> Vec<String>`; `Workspace::set_queue`, `Workspace::set_assignee`; buttons `filter-queue`, `filter-assignee`.

- [ ] **Step 1: Write the failing tests.** In `model/ticket_view_tests.rs`, add rows to `derive_filters_counts_and_sorts`' table, or a new table `queue_and_assignee_choices_filter_the_list` over the same fixtures with queues and assignees added to `Spec` (one with an invalid queue, read as `None`): `Value` lists exactly the equal ones; `Absent` lists those without, the invalid one included; nonconforming and unreadable rows always listed; the segment counts unchanged by a choice; with text, `elsewhere` counts the text's matches a choice leaves out. Add `filter_values_are_every_tickets_values_and_the_choice`: distinct, sorted, from open and closed rows, and a chosen value no row has. In `model/tickets_tests.rs`, add rows to `only_text_or_readiness_narrows_the_query` for each choice (a named edit if Task 0 records it as one). In `view/tickets_tests.rs`, `the_queue_and_assignee_menus_choose_and_clear`: open the Queue menu and choose a queue: only its tickets are listed and the button's label is "Queue: <queue>"; choose No queue: the label is "Queue: none"; choose an assignee in the Assignee menu: the label is "Assignee: <identity>"; Clear filters: both labels are "Queue: any" and "Assignee: any" and every open ticket is listed.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part F items 1 to 5. Choose the two icons from those `DesktopAssets` already loads and record the choice in the ledger.
- [ ] **Step 4: Run green**, and `desktop::view::tickets_tests::every_choice_has_its_own_label_and_the_chosen_one_is_said_in_text`, `desktop::view::tickets_tests::the_filter_bar_works_without_a_read` and `desktop::view::dock_tests::state::a_hidden_panel_keeps_its_state`, unchanged.
- [ ] **Step 5:** Static gates; commit "feat(desktop): queue and assignee filters in the ticket list"; publish; ledger; Task 6 checkpoint comment (Tasks 4 to 6).

## Task 7: Documents (Design Part G, D-1 to D-3; Acceptance A9)

- [ ] **Step 1:** Write D-1, D-2 and D-3 as design Part G words them, each a dated amendment in the paragraph it changes, in the style of the existing ones, one line per paragraph.
- [ ] **Step 2:** Read each against Contract 1 to 7: every row, check, suggestion source, chip, menu and draft rule the amendments state is the contract's, and no amendment says more than the code does.
- [ ] **Step 3:** Commit "docs: the desktop's ticket fields"; publish; ledger.

## Task 8: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` shows no conflict.
- [ ] **Step 2:** The static gates, then AGENTS.md's fast tier once with `--no-fail-fast` (tell the Cycle 04 session first). Record each target's result in the ledger; a known scheduler flake that passes alone is recorded as such.
- [ ] **Step 3:** The whole-branch review on the most capable model, with the deferred findings; one fix wave; after it, only the changed targets run again.
- [ ] **Step 4:** Update the Cycle document's Status line and Acceptance statuses from the ledger (save and publish it as a managed document); post the review-ready comment; save the ticket's status `review`.
- [ ] **Step 5:** The owner's on-screen check on a release build (`devenv shell -- cargo build --locked --release --features desktop --bin manyhands`, telling the Cycle 04 session first), against a throwaway data directory and repository, never the owner's registry: how the desktop is pointed at another data directory is checked from the source first and recorded (Unverified 4). Record the result.
- [ ] **Step 6:** After the owner approves the review: status `done`, `item sync`, then `ticket close` after the owner approves its preview; then D-4 and the documents' promotions, each with the owner's go-ahead.

## Plan Self-Review

| Contract or ruling | Task |
| --- | --- |
| 1 Rows (A1) | 4 |
| 2 Checks (A2) | 2, 4 |
| 3 Writes (A3) | 3, 4 |
| 4 Suggestions (A4) | 2, 4 |
| 5 Chips (A5) | 4, 5 |
| 6 Filters (A6) | 6 |
| 7 Drafts (A7) | 1, 4 |
| 8 Nothing else (A8) | every task's unchanged runs; 8 |
| 9 Documents (A9) | 7, 8 |
| R-1, R-2, R-3 | 1 |
| R-4, R-5 | 2 (R-4 also 4) |
| R-6 | 2, 4 |
| R-7 | 3 |
| R-8, R-10 | 4 |
| R-9 | 6 |
| E-1 | 1, 3 (and 2 for `TicketRow`) |
| E-2 to E-8 | 1 |
| E-9 | 3 |
| E-10 | 4 |
