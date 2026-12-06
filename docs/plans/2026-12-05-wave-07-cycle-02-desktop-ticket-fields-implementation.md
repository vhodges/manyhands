---
id: 01M94604BQ1RD3TZBA1HVTZFFN
title: 'Wave 07 Cycle 02 Implementation Plan: Desktop Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 02 Implementation Plan: Desktop Ticket Fields

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the desktop Cycle 01's ticket fields: Queue, Priority and Assignee rows in the ticket details, edited and checked, with suggestions; Worker and Worker since read-only; chips; queue and assignee filters in the list; the five keys named in the conflict view; and drafts that carry the three, in draft file version 2.

**Architecture:** The three fields join the library's `DraftFields::Ticket`, which the sheet's session, dirty tracking, restore, comparison and review already work on, so each of those carries them; the draft file moves to version 2 and still reads version 1, and one priority parser lives in the library (Part A). The sheet's model gains the fields, the checks and the suggestion sources (Part B); a save sends Cycle 01's `TicketFieldsWrite` with only what changed (Part C). The rows, chips, filters and conflict names are view and model work over that (Parts D to G); Part I runs only if Cycle 04 lands first.

**Tech Stack:** Rust, GPUI through `gpui_kit::*`, the desktop's test shell and fixtures, serde for the draft file.

**Spec:** [Cycle 02 design](2026-12-05-wave-07-cycle-02-desktop-ticket-fields-design.md) (revision 5), under the [Cycle document](../Cycles/wave-07-cycle-02-desktop-ticket-fields.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-05 (Cycle document decision 7): revision 5 (`2d10205f`), with the approval's edits in revision 6 (the status). Revision 1 (`9f0d292b`) had two independent reviews, and revisions 2 (`3921a043`) and 3 (`e4ecd62c`) a scoped re-review each; revisions 4 to 6 have not been independently reviewed. Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the final review.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits E-1 to E-13 and answered the Cycle document's open questions, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AKXWABH7V40A19JQ0ZV8E` on `manyhands/ticket/01M91AKXWABH7V40A19JQ0ZV8E`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session), and the orchestrator tells the Cycle 04 session before each cargo run, as the two sessions agreed. Desktop compile checks run as `devenv shell -- cargo check --locked --features desktop-test-support --tests`, on their own. If any single test command between steps runs past about 15 minutes, stop it, narrow the filter, and note the slow target in the ledger (AGENTS.md).

**Registry.** Never run this branch's desktop or CLI against the owner's registry or drafts. Ticket operations run only from the main checkout, with the CLI built from main.

**Scope.** Tasks 1 to 6b change only `src/drafts/`, `src/desktop/`, `tests/drafts/`, `tests/fixtures/drafts/`, `src/repository/context_retirement/acceptance_tests.rs` (E-1, compile only) and the ledger. Task 7 changes only the documents of design D-1 to D-3, D-5 and D-6. No other library, CLI, schema or golden change. A step that seems to need one stops for the owner.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, and the existing tests a step names as reached by its change, each by exact name. Library unit: `devenv shell -- cargo test --locked --lib drafts::<module>_tests::<test> -- --exact` (for example `drafts::compare_tests::…`). Drafts target: `devenv shell -- cargo test --locked --test drafts <module>::<test> -- --exact` (`format::…`, `access::…`). Desktop: `devenv shell -- cargo test --locked --features desktop-test-support --bin manyhands <path>::<test> -- --exact`, with the paths: `desktop::model::edit::fields::tests` (new), `desktop::model::drafts::save::tests`, `desktop::model::drafts::tests`, `desktop::model::review::tests`, `desktop::model::ticket_view::tests`, `desktop::model::tickets::tests`, `desktop::model::conflict::names::tests`, `desktop::view::draft_comparison::tests`, `desktop::view::drafts::tests`, `desktop::view::item::draft::tests`, `desktop::view::item::edit_tests::sheet_fields` (the file `view/item/sheet/fields_tests.rs`), `desktop::view::item::sheet_tests`, `desktop::view::item::header_tests`, `desktop::view::tickets::tests`, `desktop::view::dock::tests::state`. Cargo takes one filter per run, so each test is its own run. Task 0 confirms each path.
- Every run must report more than zero tests run. A run of zero is a failed step.
- A new test file is declared beside the module it tests with the `cfg` its neighbours use: `#[cfg(test)]` under `model/`, `#[cfg(all(test, feature = "desktop-test-support"))]` under `view/`.
- Desktop tests test behaviour: model state, actions, enablement, focus and what a service or the repository receives. Nothing asserts icons, colours, widths, layout, order on screen or that a view renders. Each new test sits at the cheapest layer: a model table first; a shell test only for what crosses the view (the sheet's save, the menus, the chips' focus, the restore). Variations go in one table per function. A view test reaches a new field's control from All details (`ChipField::All`) and the pane's `sheet_input(Field::…)`, or by Tab as `keyboard_tests/editing.rs:502-533` does, not through a chip, which an absent field does not have.
- No real waits.
- The fast tier runs once, in Task 8, with `--no-fail-fast`; after a fix wave only the targets whose code or tests changed run again. No SSH-tier target runs: no path in AGENTS.md's SSH table changes.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger.

**Test edits.** Only the design's named edits E-1 to E-13, and those Task 0's sweep finds, logged as E-14 onwards with their reason. Under the owner's answer to the Cycle document's open question 3, a compile-only edit or a version renumbering is applied and logged; an edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates: a field or variant is added in the task that first uses it from production code (a field with no reader fails `clippy -D warnings`), and an enum's exhaustive matches get their arms in the task that adds the variant.

**Code rules.** GPUI only through `gpui_kit::*`, never a glob import. New copy is a `pub(crate) const` in the module that owns its neighbours' copy (`model/edit/fields.rs` for the sheet's messages, `view/tickets/filter_bar.rs` for the menus), never inline. The draft and sheet types that hold typed text (`DraftFields`, `Suggestions`) derive no `Debug`, as `model/edit/fields.rs` says; `FieldChoice` derives it as `TicketQuery` and `TicketRow` already do (design R-11).

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 8, and whenever main moves. Never rebase. At each merge, check whether Cycle 04 (vh-r0fxr) or vh-j39te has landed (design R-12, Risks).

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD:manyhands/ticket/01M91AKXWABH7V40A19JQ0ZV8E`) and checks that `HEAD` equals the remote ticket branch.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (before any commit that touches Rust, and in Task 8):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

In Task 8, also the desktop feature on its own: `devenv shell -- cargo clippy --locked --features desktop --bin manyhands -- -D warnings`, which finds a field read only by tests.

**Ticket checkpoints.** The orchestrator adds a comment to vh-s86v0 after Tasks 0, 3 and 6 (and 6b when it runs) and at review-ready. Each covers every task since the last one: its commits, the tests that ran, the red runs, the rulings and the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AKXWABH7V40A19JQ0ZV8E --input <file> --non-interactive --json --request-id <ULID>`; the ticket worktree is clean and pushed first, since the command merges main into the branch if main moved and publishes it. A `ticket save` is followed by `item sync`, which publishes it.

## Review Focus

- A field the person did not change is never sent, so a file's invalid value and the worker record survive a save of something else (`MH-FIELD-005`, `MH-FIELD-004`). Task 3's table and Task 4a's view tests pin it.
- A draft written before this Cycle (version 1) is kept byte for byte until its holder writes it, then is version 2; restored, it holds the three from its base's source, so no false review opens; a version 2 draft is never refilled; a newer file is left as it is. Task 1's format and store tests and Task 4b's restore test pin it.
- A priority typed as `01`, ` 1` or `+1` is refused with its message on every save path, never saved as another number, and a saved priority leaves the tab's base verified. Tasks 1, 2 and 4a pin it.
- After an external change, the review keeps a collaborator's change to a field the person did not touch, and nothing is sent for it. Task 1's review test pins it.
- A chosen queue or assignee that no loaded ticket holds any more stays in its menu, so it can be unchosen, and Clear filters and Show all reset both menus. Task 6 pins it.

---

## File Map And Dependency Order

Desktop paths are under `src/desktop/`.

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger | — |
| 1 | `src/drafts/{schema,compare,export,mod}.rs`, their `*_tests.rs`, `tests/drafts/format.rs`, `tests/drafts/access.rs`, `tests/fixtures/drafts/` (`v2-*` new, `v3-ticket.json`), `model/review.rs` and `model/review_tests.rs`, `view/draft_comparison.rs` and its tests (E-10), `view/drafts_tests.rs` (E-6), `src/repository/context_retirement/acceptance_tests.rs` and every other `DraftFields::Ticket` literal (E-1) | 0 |
| 2 | `model/edit/fields.rs`, a new `model/edit/fields_tests.rs`, `model/tickets.rs` (`TicketRow.queue`), `view/item/sheet/fields.rs` (`ids`'s arms) | 1 |
| 3 | `model/drafts/save.rs`, `model/drafts/create.rs`, `services/requests.rs`, `services/requests/build.rs`, `model/drafts/save_tests.rs` (E-9), `model/drafts_tests.rs`, every `Intent::TicketSave`/`TicketCreate` literal (E-1) | 2 |
| 4a | `view/item/sheet/ticket.rs`, `view/item/sheet/fields.rs`, `view/item/chips.rs` (the four `ChipField` variants the rows' focus needs), `view/item/sheet/fields_tests.rs` (E-11), `view/item/sheet_tests.rs` | 3 |
| 4b | `model/edit/fields.rs` and its tests (`add_identities`, `FILE_VALUE_NOT_VALID`), `model/tickets.rs` (`TicketRow.assignee`, `.closed_by`), `view/item/sheet/fields.rs` and `ticket.rs` (the note, the suggestion sources), `view/item/sheet/fields_tests.rs`, `view/item/draft_tests.rs` | 4a |
| 5 | `view/item/chips.rs` (`chips()`), `view/item/header_tests.rs`, `model/conflict/names.rs` and `names_tests.rs` (E-12) | 4b |
| 6 | `model/tickets.rs` (`FieldChoice`, `TicketQuery`), `model/ticket_view.rs`, `view/workspace/lists.rs`, `view/tickets/filter_bar.rs`, `model/ticket_view_tests.rs` and `fixtures.rs` (E-1), `model/tickets_tests.rs` (E-13), `view/tickets_tests.rs` | 4b |
| 6b | only if Cycle 04 is on main: the workspace's loaded queue names, `view/item/sheet/fields.rs` (`take_loaded_tickets`), their tests | 6 |
| 7 | `docs/RFC/desktop-information-architecture-and-editor.md`, `docs/plans/2026-10-24-wave-03-desktop-03-rich-text-and-source-authoring-design.md`, `docs/plans/2026-10-20-wave-03-desktop-02-recoverable-drafts-design.md`, `docs/plans/2026-11-15-wave-04-cycle-05b-close-and-resolve-design.md`, `docs/RFC/implementation-queues.md` | 6 (6b) |
| 8 | — | 7 |

## Task 0: Preflight, References, Ledger

**Files:** create the ledger `docs/plans/2026-12-05-wave-07-cycle-02-desktop-ticket-fields-execution.md` (sections: Baseline, Task log, Rulings made in execution, Test edits applied, Gate runs).

- [ ] **Step 1:** In the worktree, `git status` is clean; `git fetch origin && git merge origin/main` (never rebase); record the base SHA and the merge commit. Read `git show origin/main:AGENTS.md` and note any change to the Testing Strategy or the local gate. Record whether Cycle 04 (vh-r0fxr, `RepositoryService::declared_queue_names`) or vh-j39te has landed: Cycle 04 on main brings Task 6b forward (design R-12); a draft-version change from vh-j39te stops the plan for the owner.
- [ ] **Step 2:** Re-check every path, name and signature the design's Baseline Facts cite, by the quoted text; record each that moved.
- [ ] **Step 3:** List the E-1 sites: `grep -rn 'DraftFields::Ticket {\|Intent::TicketSave {\|Intent::TicketCreate {\|TicketQuery {' src tests examples`, keeping the struct literals and the patterns without `..`; record each by file and line, and which are production code. Sweep for tests that pin what this Cycle changes beyond E-2 to E-13: the version or the "newer" fixture (`grep -rn 'version\|v2-ticket\|NewerFormat' tests/drafts src/drafts src/desktop --include=*tests*`), the comparison's field list or rows, the export's keys, the sheet's row list and its Tab walks, `ChipField::FIELDS`, the conflict names, the filter bar's controls and tab order (`keyboard_tests.rs`, `tickets_tests.rs`, `dock_tests/state.rs`). Record each further edit as E-14 onwards.
- [ ] **Step 4:** Confirm the module paths and filter strings of every test this plan names (Global Constraints, Tests), and record them.
- [ ] **Step 5:** Confirm the approval notes were left (vh-j39te; Cycle 04 vh-r0fxr). Save the ticket's status `in_progress` with `ticket save` from the main checkout (commit owned `ticket.md` edits first), then `item sync`.
- [ ] **Step 6:** Commit the ledger; publish; post the Task 0 checkpoint comment.

## Task 1: The Draft (Design Part A; R-1 to R-3; Acceptance A7)

**Files:** see the File Map.

**Interfaces:**
- Produces: `DraftFields::Ticket { title, ticket_type, status, project, team, queue: Option<String>, priority: Option<String>, assignee: Option<String>, deps, parent, body }`; `manyhands::drafts::priority_of(&str) -> Option<u32>`; draft file `VERSION = 2` with `queue`, `priority`, `assignee` in a ticket's fields; `compare::Field::{Queue, Priority, Assignee}` after `Team`, eleven in `FIELDS`.

- [ ] **Step 1: Fixtures.** Apply E-3: rename `tests/fixtures/drafts/v2-ticket.json` to `v3-ticket.json` and set `"version": 3`. Create `v2-document.json` and `v2-comment.json` as `v1-document.json` and `v1-comment.json` with `"version": 2`, and `v2-ticket.json` as `v1-ticket.json` with `"version": 2`, `"queue": null`, `"priority": null`, `"assignee": null` in `base.fields`, and `"assignee": "Ada Lovelace <ada@example.com>"`, `"priority": "2"`, `"queue": "implementation"` in `current`, keys in the sorted order `encode` writes.
- [ ] **Step 2: Write the failing tests.**
  - `src/drafts/compare_tests.rs`: `a_priority_is_written_one_way`, one table of `priority_of`: `"0"` → 0, `"7"` → 7, `"2147483647"` → 2147483647; `""`, `"01"`, `"00"`, `"+1"`, `"-1"`, `" 1"`, `"1 "`, `"1.0"`, `"2147483648"`, `"99999999999"`, `"abc"`, `"١"` (a non-ASCII digit) → `None`. `the_fields_of_an_item_include_its_queue_priority_and_assignee`: `DraftFields::of` an item with `fields.queue`, `fields.priority: Some(7)` and `fields.assignee` gives them, `priority` as `"7"`, and `priority_of` of that text is 7; with all `None`, `None`s. Apply E-8, and add `each_new_field_is_compared`, a new table: queue changed by mine, priority by theirs, assignee by both the same.
  - `src/drafts/schema_tests.rs`: `a_ticket_draft_keeps_its_queue_priority_and_assignee`: a draft with `queue: Some("implementation")`, `priority: Some("01")` (kept as typed) and `assignee: Some("Ada Lovelace <ada@example.com>")` round-trips through `encode` and `decode`.
  - `src/drafts/export_tests.rs`: apply E-7; add `export_writes_a_valid_priority_as_a_number_and_an_invalid_one_as_text` (`"2"` as the integer 2; `"01"` as the text `"01"`; absent as `null`).
  - `tests/drafts/format.rs`: apply E-2 and E-4; add `version_1_files_are_read_and_written_as_version_2`: each `v1-*` file decodes; the document and the comment encode to exactly their `v2-*` bytes; the ticket (whose base source is not a whole ticket) decodes with the three `None` in `base.fields` and `current`, and its encoding holds `"version": 2` and decodes again to the same draft. Add `a_version_1_ticket_draft_takes_its_fields_from_its_base_source`, a table over `v1-ticket.json` with its `base.source` replaced by a whole ticket file (front matter with `id: 01M5CS4MJ0G7B0MPJD0KN0QMYA`, the base path's ID, a title, type and status, `manyhands_managed: true` and `manyhands_kind: ticket`): holding `queue: implementation`, `priority: 2` and `assignee: Ada Lovelace <ada@example.com>`, it decodes with those three in `base.fields` and in `current` (priority `"2"`); with `priority: "x"`, the priority stays `None` and the others are taken; the same file at `"version": 2`, with the three in `base.fields` and `"queue": null` in `current`, keeps the current queue `None`. Add `a_version_1_file_is_kept_until_its_holder_writes_it`, beside `a_file_with_a_time_out_of_range_is_listed_damaged_and_kept`, with the same store support: `v1-ticket.json` written into the store as `<its id>.json` is listed readable and is byte for byte the same after the listing and after a claim; after the claim holder's write it decodes as version 2.
  - `tests/drafts/access.rs`: apply E-5.
  - `model/review_tests.rs`: `the_review_carries_queue_priority_and_assignee`: for each of the three, base `None`, theirs a value, mine `None`: the field's change is Theirs, its default choice Theirs, and the choices' result holds theirs; `base_as_read` normalizes the three as it does Project; and the result's field equals the new base's, so that `fields_write` (Task 3) sends nothing for it.
  - `view/draft_comparison.rs`'s tests: apply E-10. `view/drafts_tests.rs`: apply E-6.
- [ ] **Step 3: Run each red** by exact name (they fail to compile or fail).
- [ ] **Step 4: Implement** design Part A items 1 to 7 in `src/drafts/`, `priority_of` re-exported from `src/drafts/mod.rs` as the module's other public items are. `decode` reads versions 1 and 2 with `FileFields`, and migrates a version 1 ticket draft in memory from its base's source (`canonical::parse_item` with the base's path; for `CanonicalItem::Ticket`, `canonical::ticket_fields`); a version above `VERSION` stays `NewerFormat`, any other `Damaged`.
- [ ] **Step 5: The desktop's exhaustive sites** (design Part A item 8): `model/review.rs` (`base_as_read` treats the three as `project`; `take` copies them for `Field::Queue`, `Field::Priority`, `Field::Assignee`), `view/draft_comparison.rs` (`field_name`, `field_value`, `NAMED` with the three after `Team`). Apply E-1 to every `DraftFields::Ticket` literal and exhaustive pattern in production and tests, `src/repository/context_retirement/acceptance_tests.rs` included (absent values).
- [ ] **Step 6: Run green** each Step 2 test, then `desktop::view::item::draft::tests::restore_attaches_the_draft_and_writes_nothing_to_the_repository`, whose restore path the change reaches.
- [ ] **Step 7:** `devenv shell -- cargo check --locked --features desktop-test-support --tests`; static gates; commit "feat(drafts): carry queue, priority and assignee in draft file version 2"; publish; ledger.

## Task 2: The Sheet's Fields (Design Part B items 1 to 4 and part of 5; R-4, R-5; Acceptance A2, A4)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 1's `DraftFields::Ticket` fields and `drafts::priority_of`.
- Produces: `Field::{Queue, Priority, Assignee}`; `invalid_message(&DraftFields, Field) -> Option<&'static str>`; `QUEUE_NOT_VALID`, `PRIORITY_NOT_VALID`, `ASSIGNEE_NOT_VALID` (exact copy in design Part B item 3); `missing` with the invalid messages after the required ones; `Suggestions`' queue and assignee sets, with `of_open_rows` adding queues and `add(Field::Assignee, …)` refusing what is not a person's identity; `TicketRow { …, queue: Option<String> }`. Items with no production reader before Task 4b (`add_identities`, `FILE_VALUE_NOT_VALID`, `TicketRow.assignee` and `.closed_by`) land there.

- [ ] **Step 1: Write the failing tests** in a new `model/edit/fields_tests.rs` (declared `#[cfg(test)] #[path = "fields_tests.rs"] mod tests;` in `model/edit/fields.rs`):
  - `each_new_field_is_read_written_and_checked`: one table over Queue, Priority and Assignee: `with_value` stores the text exactly and `""` as absent; `value` reads absent as `""`; `invalid_message` gives `None` for an absent or valid value, `QUEUE_NOT_VALID` for `"a\tb"`, `PRIORITY_NOT_VALID` for `"01"` and `"+1"`, `ASSIGNEE_NOT_VALID` for `"Ada"` and `"Ada <ada>"`.
  - `the_save_gate_names_a_missing_field_before_an_invalid_one`: `missing` gives `TICKET_NEEDS_TYPE` for an empty type with an invalid priority, `PRIORITY_NOT_VALID` once the type is filled, `ASSIGNEE_NOT_VALID` for a valid priority and an invalid assignee, `None` for all valid.
  - `queues_are_suggested_from_open_tickets`: `Suggestions::of_open_rows` over rows built with `TicketRow::from_item` (an open item with queue `q1`, a closing one with `q2`, a closed one with `q3`) offers `q1` and `q2` for Queue; `add(Field::Assignee, …)` adds `Ada Lovelace <ada@example.com>` and refuses `not an identity` and `worker-1 <noreply@manyhands.invalid>`; Priority offers nothing.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part B items 1 to 4 and item 5's queue and assignee sets, `of_open_rows`' queues and `add`'s identity rule, and `TicketRow.queue` in `from_item` (`None` in `unreadable`). Give `ids` its three arms (design Part D item 3) so the view compiles; nothing draws the new fields yet.
- [ ] **Step 4: Run green**, and `desktop::view::item::edit_tests::sheet_fields::a_closing_ticket_s_values_are_suggested_and_a_closed_ticket_s_are_not` and `desktop::model::tickets::tests::rows_are_made_from_the_librarys_entries`, which the change reaches.
- [ ] **Step 5:** Static gates; commit "feat(desktop): the ticket fields in the sheet's model"; publish; ledger.

## Task 3: Writes (Design Part C; R-7; Acceptance A3)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 1's `drafts::priority_of`.
- Produces: `Intent::TicketSave { …, fields: TicketFieldsWrite }`, `Intent::TicketCreate { …, fields: TicketFieldsWrite }`; `fields_write(mine: &DraftFields, base: Option<&DraftFields>) -> Option<TicketFieldsWrite>` in `model/drafts/save.rs`.

- [ ] **Step 1: Write the failing tests.**
  - `model/drafts/save_tests.rs`: `fields_write_sends_only_what_changed`, one table: base and mine equal (all three `Unchanged`); queue changed (`Set("q2")`); assignee emptied (`Clear`); priority `"3"` to `"4"` (`Set(4)`); base and mine both `None`, as for a file's invalid value (`Unchanged`); a create with queue `"q"` and priority `"2"` (`Set("q")`, `Set(2)`, assignee `Unchanged`); a create with none (default); mine's priority `"x"`, queue `"a\tb"` or assignee `"Ada"` (`None`); a document's fields (default). Apply E-9. Add `a_ticket_save_and_create_carry_their_fields_write`: `save_intent` of a ticket whose queue changed to `"q"` gives an `Intent::TicketSave` whose `fields.queue` is `Set("q")` and the others `Unchanged`; `create_intent` of a new ticket with priority `"2"` gives `fields.priority` `Set(2)`.
  - `model/drafts_tests.rs`: `a_new_ticket_shows_its_queue_priority_and_assignee`: `shown_new_item` of a draft with the three gives `item.fields` with them, priority `Some(2)` for `"2"` and `None` for `"x"`, worker `None`.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part C items 1 to 4: the `fields` member of both intents, `fields_write`, its use in `save_intent` and `create_intent`, `Intent::build` passing `fields` to both inputs, `shown_new_item`. Apply E-1 to every `Intent::TicketSave` and `Intent::TicketCreate` literal and exhaustive pattern (`TicketFieldsWrite::default()`).
- [ ] **Step 4: Run green**, and the tests in `services/requests_tests.rs` that E-1 touched, each by name.
- [ ] **Step 5:** Static gates; commit "feat(desktop): saves and creates send the ticket fields that changed"; publish; ledger; Task 3 checkpoint comment (Tasks 1 to 3).

## Task 4a: The Sheet's Rows And Checks (Design Part D items 1 to 3; R-10; Acceptance A1 to A3)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces: rows `sheet-queue`, `sheet-priority`, `sheet-assignee`, `sheet-worker`, `sheet-worker-since`; value ids `item-queue`, `item-priority`, `item-assignee`, `item-worker`, `item-worker-since`; control ids per design Part D item 3; `ChipField::{Queue, Priority, Assignee, Worker}` (variants, `key`, `id`, `FIELDS` entries after `Team`, `field_of`), used by the rows' focus, with no chip drawn yet.

- [ ] **Step 1: Write the failing view tests** in `view/item/sheet/fields_tests.rs`, each reaching the new controls from All details and `sheet_input` (Global Constraints, Tests), with a helper `set_field(shell, Field, typed)` beside `set`:
  - `each_new_field_is_set_and_cleared_through_the_sheet`: a ticket committed with `worker: Grace Hopper <grace@example.com>` and `worker_since: 2026-12-05T10:00:00Z`; for Queue, Priority and Assignee in turn, type a valid value, save, and find it in the committed file (`priority: 3` as an integer); then empty it, save, and find no such key; after every save, `worker` and `worker_since` are in the file unchanged.
  - `an_invalid_priority_or_assignee_blocks_the_save`, as `an_empty_required_field_shows_its_message_and_save_is_disabled` does for a required field: type `01` in Priority: the field's message is `PRIORITY_NOT_VALID`, Save is disabled with it as the reason, and the header's Save, `secondary-s` and the close dialog's Save send nothing (the committed file unchanged); the same for `Ada` in Assignee with `ASSIGNEE_NOT_VALID`; fixing the value enables Save.
  - `a_saved_priority_leaves_the_base_verified`: type `5` in Priority and save; the session's base then holds an observation; change the Title and save again: the new title is committed.
  - `a_new_ticket_is_created_with_its_fields`: create a ticket, set the three in its sheet, save: the committed file holds them.
  - Apply E-11.
  In `view/item/sheet_tests.rs`, `the_ticket_fields_and_the_worker_record_are_shown`: a ticket with the three and a worker record: the rows' values; Worker and Worker since read-only, with no control while editing; a ticket without a worker record: no `sheet-worker` or `sheet-worker-since`.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part D items 1 to 3: the row constants, `ticket_rows`' table and the Worker and Worker since rows, `field_of`, and `control_row`'s message; `ChipField::{Queue, Priority, Assignee, Worker}` in `chips.rs` for the rows' focus.
- [ ] **Step 4: Run green**, and `desktop::view::item::sheet_tests::ticket_details_show_every_row_of_the_design`, `desktop::view::item::edit_tests::sheet_fields::each_named_control_edits_its_field_and_marks_the_tab_dirty` and `desktop::view::item::edit_tests::sheet_fields::an_empty_required_field_shows_its_message_and_save_is_disabled`, which the change reaches.
- [ ] **Step 5:** Static gates; commit "feat(desktop): queue, priority, assignee and the worker record in the ticket details"; publish; ledger.

## Task 4b: The File's Invalid Values, Suggestions And Restore (Design Part B item 5 and 6, Part D items 4 to 6; R-6, R-8, R-13; Acceptance A1, A4, A7)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 4a's rows.
- Produces: `FILE_VALUE_NOT_VALID` and the notes `sheet-<field>-file-problem`; `Suggestions::add_identities(rows)`; `TicketRow { …, assignee: Option<String>, closed_by: Option<String> }`.

- [ ] **Step 1: Write the failing tests.**
  - `model/edit/fields_tests.rs`: `identities_are_suggested_from_every_ticket`: `add_identities` over rows built with `TicketRow::from_item` (an assignee on an open item, an assignee on a closed item, a closer, a closer `Manyhands` that is not an identity, and a closer `worker-1 <noreply@manyhands.invalid>`) offers the three people's identities, sorted, for Assignee.
  - `view/item/sheet/fields_tests.rs`: `a_files_invalid_value_is_shown_and_kept_until_replaced`, a table over Queue (`queue: ""`), Priority (`priority: "1"`) and Assignee (`assignee: nobody`): the row is empty and its note says `FILE_VALUE_NOT_VALID`; editing the Title and saving leaves the value in the committed file; emptying the field again sends nothing for it (K-9); typing a valid value and saving replaces it and the note goes. `queue_and_assignee_suggestions_come_from_loaded_tickets`: loaded tickets with queues and assignees, a closed ticket with a closer, and a comment on the edited ticket by an agent's identity, `Implementer <implementer@example.com>`: focus in Queue offers the open tickets' queues; focus in Assignee offers the assignees and the closer, and not the comment's author; choosing one fills the field.
  - `view/item/draft_tests.rs`: `a_restored_draft_brings_back_the_three_as_typed`, copying `restore_attaches_the_draft_and_writes_nothing_to_the_repository`: store a ticket draft whose current fields hold queue `implementation`, priority `01` and an assignee; restore: `draft-field` lists "Queue: implementation" and "Priority: 01"; Continue editing: the sheet's three controls hold them exactly, Priority shows `PRIORITY_NOT_VALID`, and Save is disabled. `a_version_1_draft_of_a_ticket_with_a_queue_restores_without_a_review`: a ticket committed with `queue: implementation`; a draft of it created through `fixture.draft_store().create(…)` (as `test_support/drafts.rs:31-67` does) whose file is then rewritten as version 1 without the three keys; restore and Continue editing: no review opens, and the Queue control holds `implementation`.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part D items 4 to 6 and Part B items 5 (`add_identities`) and 6: the note, `take_loaded_tickets`' new sources, `TicketRow.assignee` and `.closed_by` (`None` in `unreadable`).
- [ ] **Step 4: Run green.**
- [ ] **Step 5:** Static gates; commit "feat(desktop): invalid file values, identity suggestions and restored ticket fields"; publish; ledger.

## Task 5: Chips And Conflict Names (Design Parts E and G; decision 1; Acceptance A5, A9)

**Files:** see the File Map.

**Interfaces:**
- Consumes: Task 4a's `ChipField` variants and the rows' focus.
- Produces: `chips()` drawing the four; the five keys' names in the conflict view.

- [ ] **Step 1: Write the failing tests.** In `view/item/header_tests.rs` (copy `ticket_chips_show_type_status_project_team_and_parent`'s setup): `the_ticket_field_chips_show_when_present`: a ticket with the three and a worker record shows `chip-queue` "Queue implementation", `chip-priority` "Priority 2", `chip-assignee` "Assignee Ada Lovelace" and `chip-worker` with the worker's name; a ticket without them shows none of the four. `each_field_chip_opens_the_details_on_its_row`: each of the four opens the sheet with its row's control (while editing) or row (while viewing) focused, by click and by keyboard, as `each_chip_and_all_details_open_the_sheet_and_focus_its_field` does. In `model/conflict/names_tests.rs`, apply E-12.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part E item 2 (`chips()`'s four pushes) and Part G.
- [ ] **Step 4: Run green**, and `desktop::view::item::header_tests::ticket_chips_show_type_status_project_team_and_parent` and `desktop::view::item::sheet_tests::each_chip_and_all_details_open_the_sheet_and_focus_its_field`, which the change reaches.
- [ ] **Step 5:** Static gates; commit "feat(desktop): chips for queue, priority, assignee and worker; their names in conflicts"; publish; ledger.

## Task 6: The List's Filters (Design Part F; R-9, R-11; decision 2; Acceptance A6)

**Files:** see the File Map.

**Interfaces:**
- Consumes: `TicketRow.queue` (Task 2) and `.assignee` (Task 4b).
- Produces: `FieldChoice { Any, Value(String), Absent }` with `admits`; `TicketQuery { …, queue: FieldChoice, assignee: FieldChoice }`; `filter_values(rows, value, chosen) -> Vec<String>`; `Workspace::set_queue`, `Workspace::set_assignee`; buttons `filter-queue`, `filter-assignee`.

- [ ] **Step 1: Write the failing tests.**
  - `model/ticket_view_tests.rs`: `queue_and_assignee_choices_filter_the_list`, a new table over items built with the fixtures' `item(&Spec)` and then given `item.fields` (one with an invalid queue and one with an invalid assignee, both read as `None`): `Value` lists exactly the equal ones; `Absent` lists those without, the invalid ones included; nonconforming and unreadable rows always listed; the segment counts unchanged by a choice; with text, `elsewhere` counts the text's matches a choice leaves out. `filter_values_are_every_tickets_values_and_the_choice`: distinct, sorted, from open and closed rows, and a chosen value no row has.
  - `model/tickets_tests.rs`: apply E-13. Apply E-1 to `model/ticket_view_tests/fixtures.rs`' `TicketQuery` literal.
  - `view/tickets_tests.rs`: `the_queue_and_assignee_menus_choose_and_reset`: open the Queue menu and choose a queue: only its tickets are listed and the button's label is "Queue: <queue>"; choose No queue: the label is "Queue: none"; choose an assignee in the Assignee menu: the label is "Assignee: <identity>"; then `Workspace::clear_filters` through `act`, as `dock_tests/state.rs` does: both labels are "Queue: any" and "Assignee: any"; choose again, then `Workspace::show_all` through `act`: both reset.
- [ ] **Step 2: Run each red.**
- [ ] **Step 3: Implement** design Part F items 1 to 5. Choose the two icons from those `DesktopAssets` already loads and record the choice in the ledger.
- [ ] **Step 4: Run green**, and `desktop::view::tickets::tests::every_choice_has_its_own_label_and_the_chosen_one_is_said_in_text`, `desktop::view::tickets::tests::the_filter_bar_works_without_a_read` and `desktop::view::dock::tests::state::a_hidden_panel_keeps_its_state`, which the change reaches.
- [ ] **Step 5:** Static gates; commit "feat(desktop): queue and assignee filters in the ticket list"; publish; ledger; Task 6 checkpoint comment (Tasks 4a to 6).

## Task 6b: Queues From Definitions (Design Part I; R-12; Acceptance A4) — only if Cycle 04 is on main

- [ ] **Step 1: Design checkpoint.** Read the merged `RepositoryService::declared_queue_names` and how the workspace reads and keeps `Tickets`; record in the ledger the read kind and where the names are kept, by design Part I. The orchestrator reviews this before any code.
- [ ] **Step 2: Write the failing test** in `view/item/sheet/fields_tests.rs`: a repository whose published definitions declare a queue no ticket has: focus in Queue offers it.
- [ ] **Step 3: Run it red; implement** the background read, the kept names and their `add(Field::Queue, …)` in `take_loaded_tickets`; run it green.
- [ ] **Step 4:** Static gates; commit "feat(desktop): queues from the repository's definitions among the suggestions"; publish; ledger; checkpoint comment. Tell the Cycle 04 session it is done.

## Task 7: Documents (Design Part H, D-1 to D-3, D-5 and D-6; Acceptance A10)

- [ ] **Step 1:** Write D-1, D-2, D-3, D-5 and D-6 as design Part H words them, each a dated amendment in the paragraph it changes, in the style of the existing ones, one line per paragraph.
- [ ] **Step 2:** Read each against Contract 1 to 9: every row, check, suggestion source, chip, menu, name and draft rule the amendments state is the contract's, and no amendment says more than the code does.
- [ ] **Step 3:** Commit "docs: the desktop's ticket fields"; publish; ledger.

## Task 8: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved; check again whether Cycle 04 landed (Task 6b now, if so) or vh-j39te changed the draft file (stop); `git merge-tree --write-tree HEAD origin/main` shows no conflict.
- [ ] **Step 2:** The static gates and the desktop feature's own clippy (Global Constraints), then AGENTS.md's fast tier once with `--no-fail-fast` (tell the Cycle 04 session first). Record each target's result in the ledger; a known scheduler flake that passes alone is recorded as such.
- [ ] **Step 3:** The whole-branch review on the most capable model, with the deferred findings; one fix wave; after it, only the changed targets run again.
- [ ] **Step 4:** The owner's on-screen check (Acceptance A11) on a release build, `devenv shell -- cargo build --locked --release --features desktop --bin manyhands` (tell the Cycle 04 session first). Give the owner: a fresh temporary directory `D`; a throwaway repository made with `git init`, a local `user.name` and `user.email`, and one commit; the build run as `devenv shell -- env XDG_DATA_HOME=D/data target/release/manyhands` (Devenv gives GPUI its Wayland library path), where the repository is added through Add repository with no remote; and A11's checklist. The SSH keys and Export's folder stay the owner's and the check uses neither (design, Testing). Never run it against the owner's registry or drafts. Record the result. A failure returns to Step 3's fix wave.
- [ ] **Step 5:** Update the Cycle document's Status line and Acceptance statuses from the ledger (a revision, saved and published as a managed document); post the review-ready comment; save the ticket's status `review`, then `item sync`.
- [ ] **Step 6:** After the owner approves the review, and immediately before the close, tell the Cycle 04 session (which then holds its own pre-close check until this close is done), then fetch and check `origin/main` for Cycle 04 (R-12). If it has merged and Task 6b has not run: merge `origin/main` and check it with `git merge-tree --write-tree HEAD origin/main`; run Task 6b with its design checkpoint and its changed tests; rerun the fast-tier targets both Cycles changed; a review of it; and the owner's approval again; then come back here. If the Cycle 04 session tells this one first, hold this check until its close is done. Then status `done`, `item sync`, and `ticket close` after the owner approves its preview (with the key loaded in ssh-agent, or at the owner's terminal); then D-4, a closure revision of the Cycle document, and the documents' promotions, each with the owner's go-ahead. Native CI runs after merge, on main, only when the owner approves dispatching it; a native failure is follow-on work.

## Plan Self-Review

| Contract, ruling or edit | Task |
| --- | --- |
| 1 Rows (A1) | 4a, 4b |
| 2 Checks (A2) | 2, 4a |
| 3 Writes (A3) | 3, 4a, 4b |
| 4 Suggestions (A4) | 2, 4b, 6b |
| 5 Chips (A5) | 4a, 5 |
| 6 Filters (A6) | 6 |
| 7 Drafts (A7) | 1, 4b |
| 8 Nothing else (A8) | every task's runs of the tests its change reaches; 8 |
| 9 Conflicts (A9) | 5 |
| 10 Documents (A10) | 7, 8 |
| On-screen check (A11) | 8 |
| R-1, R-2, R-3 | 1 (R-2 also 4b) |
| R-4 | 1, 2, 4a |
| R-5 | 2 |
| R-6 | 2, 4b |
| R-7 | 3, 4a |
| R-8, R-13 | 4b |
| R-9, R-11 | 6 |
| R-10 | 4a |
| R-12 | 0, 6b, 8 (Step 6) |
| E-1 | 1, 3, 6 |
| E-2 to E-8, E-10 | 1 |
| E-9 | 3 |
| E-11 | 4a |
| E-12 | 5 |
| E-13 | 6 |
