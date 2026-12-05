---
id: 01M94603H1QT04Y4W3KBEKBPCZ
title: 'Wave 07 Cycle 02 Design: Desktop Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 02 Design: Desktop Ticket Fields

Ticket: vh-s86v0 (`01M91AKXWABH7V40A19JQ0ZV8E`). Cycle document: [Wave 07 Cycle 02](../Cycles/wave-07-cycle-02-desktop-ticket-fields.md). Plan: [Cycle 02 implementation plan](2026-12-05-wave-07-cycle-02-desktop-ticket-fields-implementation.md).

Status: **draft**, 2026-12-05, revision 1. Not yet reviewed.

## Intent And Approval Boundary

This design says how the Cycle document's Required Contract is built: what the draft holds and how its file changes version, what the details sheet's model and rows do with the three fields, what a save and a create send, where suggestions come from, what the chips and the list's filters do, and which documents are amended. It settles what the RFC leaves to planning as rulings (R-n), each with its cost if wrong, and lists every edit to a pre-existing test (E-n) and every document amendment (D-n). The contract itself is the Cycle document's; where this design and that document disagree, the Cycle document governs and this design is corrected.

## Conventions

- File references are to the ticket branch at `74912606`, which is `origin/main` `bf58dbc1` merged. Line numbers drift; a step finds its site by the quoted text, not the number. Desktop paths are under `src/desktop/` unless they start with `src/`, `tests/` or `docs/`.
- "The three fields" are `queue`, `priority` and `assignee`, the ones people set. "The worker record" is `worker` and `worker_since`, which only the dispatcher writes.
- "Absent" means the item's field is `None`: the key is missing or `null`, or its value is invalid (Cycle 01 Contract 1), which the item's `problems` then report.
- "The sheet" is the ticket details sheet of Wave 03 D3; "the session" is an item tab's edit session, whose fields besides the body are `meta: DraftFields`.

## Baseline Facts

1. `DraftFields::Ticket { title, ticket_type, status, project: Option<String>, team: Option<String>, deps: Vec<String>, parent: Option<String>, body }` is a library type (`src/drafts/schema.rs:68-87`). It has no field for the three. The sheet edits a session's `meta: DraftFields` (`view/item/edit.rs:144-165`); a tab is dirty while `current != base.fields` (`edit.rs:198`), so typing a value back makes it clean.
2. The draft file: `FORMAT = "manyhands-draft"`, `VERSION: u64 = 1` (`src/drafts/schema.rs:13-14`). `fields_value` writes a ticket's keys through `object()`, sorted, with `project`, `team` and `parent` as explicit `null` when absent (`:156-187`). `decode` reads `format` and `version` first: above 1 is `NewerFormat { version }`, any other version but 1 is `Damaged`, then `FileDraft` is read with serde (`:424-445`). `FileFields::Ticket` mirrors `DraftFields::Ticket` with `#[serde(rename = "type")]` and no `deny_unknown_fields` or `default` (`:318-336`), and `From<FileFields> for DraftFields` copies it field by field. A file that cannot be read is listed unreadable and kept byte for byte (`src/drafts/store.rs:166-206`).
3. The version has never changed (`git log -S VERSION -- src/drafts/schema.rs`: one commit). The D2 design fixed the rule for the first change: "an older version is migrated in memory and written in the new version only on the next write by its claim holder; a failed migration is `Unreadable` and the file is untouched", with "The first real migration arrives with version 2 and must add its own test" (`docs/plans/2026-10-20-wave-03-desktop-02-recoverable-drafts-design.md:160-166`, ruling R7 at `:979`). The desktop RFC says "Their schema is versioned; migration failure preserves the original file" (`docs/RFC/desktop-information-architecture-and-editor.md:213-214`).
4. Fixtures `tests/fixtures/drafts/v1-ticket.json`, `v1-document.json`, `v1-comment.json` and `v2-ticket.json`; the last is `v1-ticket.json` with `"version": 2` and `"future_field": true`, the "newer format" case. Tests that use version 2 as newer: `a_newer_version_is_reported_with_its_number` (`tests/drafts/format.rs:32-38`), `damaged_and_newer_files_survive_the_store_byte_for_byte` (`tests/drafts/access.rs:126-150`), and the inline `NEWER` of `a_newer_format_file_is_left_byte_identical` (`view/drafts_tests.rs:165`, `:558-575`). `golden_files_decode_and_encode_to_the_same_bytes` (`tests/drafts/format.rs:21-30`) round-trips the three `v1-*` files. `a_greater_version_is_newer_format` (`src/drafts/schema_tests.rs:156-164`) uses version 9.
5. `DraftFields::of(&ItemDto)` builds a ticket's draft fields from the item and reads nothing of `item.fields` (`src/drafts/compare.rs:20-37`); `DraftBase::of` uses it (`:40-57`). `compare::Field { Title, Type, Status, Project, Team, Deps, Parent, Body }` and `FIELDS: [Field; 8]` fix the comparison's fields and order (`:69-89`); `value` gives each its comparable value (`:121-140`). `every_field_of_a_ticket_is_compared_in_a_fixed_order_with_the_body_last` and `each_change_is_told_apart_per_field` (`src/drafts/compare_tests.rs:300-368`) pin the list.
6. `export::markdown` writes a ticket draft's front matter as `title`, `type`, `status`, `project`, `team`, `deps`, `parent` (`src/drafts/export.rs:21-54`); `src/drafts/export_tests.rs:73` asserts seven keys.
7. The sheet's model, `model/edit/fields.rs`: `Field { Title, Type, Status, Project, Team }` (`:38-46`), `Field::TICKET` in the sheet's order (`:48-55`), `suggested()` is every field but the Title (`:69-71`), `value` reads an absent Project or Team as `""` (`:75-89`), `with_value` stores the text exactly as typed and an emptied Project or Team as `None` (R-27, `:94-107`), `required_message` and `missing`, the one save gate's reason (`:111-131`), and `Suggestions` with `of_open_rows` (open and closing rows only), `add` (skips an empty value) and `offered` (at most `OFFERED = 8`, those holding the typed text ignoring case) (`:133-206`). Nothing tests this module directly.
8. The sheet's view: `field_of(ChipField)` and `ids(Field)` (`view/item/sheet/fields.rs:61-98`), `control_row` (label, Kit `Input`, red border and `required_message`, suggestion buttons while focus is in the row; `:259-330`), `named_value` (`:247-254`) and `take_loaded_tickets`, which builds `Suggestions` each frame from the loaded `Tickets` rows of the tab's repository and the item's own values (`:336-353`). `ticket_rows` draws Title, then Type, Status, Project and Team from one table of `(Row, value id, ChipField, Field, &Option<String>)`, then the relationship rows, Other fields, Facts and the file's rows (`view/item/sheet/ticket.rs:35-42`, `:160-207`).
9. The save gate: `save_blocked` is `missing_field` (`fields::missing` over the session's `meta`) or the relationship block; Save is disabled with the reason as its tooltip, and `start_save` and `save_stopped` refuse with it (`view/item/edit/save_view.rs:125-154`, `view/item/edit/save.rs:186-206`, `:294-304`). The new-ticket dialog uses `missing` and `required_message` too (`view/create.rs:65`, `view/create/form.rs:202`).
10. The save: `save_intent(target, fields, base)` builds `Intent::TicketSave { root, id, title, ticket_type, status, project, team, body, deps, parent, observation }` with `deps_write` and `parent_write`: `Unchanged` when equal to the base's, `Clear` when emptied, `Set` otherwise (`model/drafts/save.rs:66-147`). `Intent::TicketSave` (`services/requests.rs:254-267`) becomes `TicketSaveInput { …, metadata: Default::default(), fields: Default::default() }` (`services/requests/build.rs:215-243`); `Intent::TicketCreate` likewise (`:294-310`), from `create_intent` (`model/drafts/create.rs:180-228`). `shown_new_item` builds a never-created ticket's `ItemDto` with `fields: TicketFieldsDto::default()` (`model/drafts/create.rs:100-150`). `base_after_save` adopts the item read after a save as the new base only when `DraftBase::of(item).fields == *submitted`; otherwise the base is unverified, with no observation (`model/drafts/save.rs:44-64`).
11. The library (Cycle 01): `TicketFieldsWrite { queue: RelationshipWrite<String>, priority: RelationshipWrite<u32>, assignee: RelationshipWrite<String> }`, default all `Unchanged` (`src/repository.rs:972-979`); `TicketCreateInput.fields` takes no `Clear` and `TicketSaveInput.fields` does (`src/repository/mutation/bind/ticket.rs:47-82`); `check_fields` refuses a bad `Set` and a create's `Clear` with `invalid_input` before anything is read (`:435-454`). `manyhands::canonical::{PRIORITY_MAX, is_valid_queue, is_valid_priority, is_valid_identity}` are public (`src/canonical.rs:16-19`; `src/canonical/fields.rs:9`, `:112-137`). `TicketFieldsDto { queue, priority: Option<u32>, assignee, worker, worker_since }` is flattened into `ItemDto` as `item.fields` (`src/repository/read/dto.rs:540-550`, `:570-573`); a value that is invalid is `None` there, with its problem in `problems`.
12. The ticket list: one read of every ticket, `read_filter() = TicketFilter::default()` (`model/tickets.rs:125-128`). `TicketRow` keeps `project` and `team` for suggestions and nothing of the three, the worker record or `closed_by` (`:227-286`). `TicketQuery { closure, readiness, text, sort }` (`:78-96`), `narrowed()` is text or readiness (`:100-102`). `derive` counts the lifecycle segments over the rows the text matches, keeps those `listed_under` the closure and readiness, and counts as `elsewhere` the text's matches that the other filters leave out (`model/ticket_view.rs:104-120`, `:165-208`). Nonconforming and unreadable rows pass every filter (R-9). The Workspace's `set_readiness`, `clear_filters` (readiness to Any, text to empty, lifecycle kept) and `show_all` (readiness Any, lifecycle All) change the query (`view/workspace/lists.rs:236-300`). The filter bar is the segments, `readiness_menu` (a `Button` with `dropdown_menu` of `PopupMenuItem::checked` items) and the find input, in that order (`view/tickets/filter_bar.rs:47-58`, `:102-224`). The query is not persisted.
13. The header's chips: `ChipField { Type, Status, Project, Team, Parent, WaitingOn, Author, Date, Updated, All }`, `FIELDS: [Self; 10]` (the pane's focus order; the sheet keeps one focus handle per field, `view/item/sheet.rs:137-142`), `key()` and `id()` (`view/item/chips.rs:41-97`); `chips()` pushes Project and Team only when present (`:237-275`).
14. Identities: `ClosureDto.closed_by` (shown as given in the closure sentence, `view/item/sheet/facts.rs:40-55`), `CommentDto.author: Option<String>`, which the library does not check as an identity (`src/repository/read/dto.rs:777`), and an open item's comments, `ItemView::comments() -> Option<&ListState<CommentListDto>>` (`model/item.rs:200-207`, `:284`). `display_name(author)` gives the name before a trailing `<address>` (`model/discussion.rs:94-110`); it splits at the last `<`, the library's identity at the first `" <"`, which agree for every valid identity, since its name holds no `<`.
15. A ticket's problems: the Problems section lists each problem the desktop does not handle itself by its code and the library's guidance (`view/item/details.rs:246-283`); the four field codes have guidance (`src/results.rs:843-850`).
16. The ticket draft literal is wide: `DraftFields::Ticket {` appears 119 times in 53 files and `Intent::TicketSave {` or `Intent::TicketCreate {` 53 times, patterns with `..` among them (grep at `74912606`). Exhaustive sites: `model/review.rs` (`normalized`, `take`), `view/draft_comparison.rs` (`field_name`, `field_value`, `NAMED`), `model/drafts/create.rs`, `model/drafts/save.rs`, `src/drafts/{schema,compare,export}.rs`, and the test sites the research listed (Unverified 1).
17. No other ticket branch differs from `origin/main` under `src/desktop/`, `src/drafts/`, `tests/drafts/` or `tests/fixtures/drafts/`, and no ticket on main carries `queue`, `priority`, `assignee` or `worker` (checked at `bf58dbc1`).

## Part A: The Draft (Contract 7)

1. `DraftFields::Ticket` gains `queue: Option<String>`, `priority: Option<String>` and `assignee: Option<String>`, after `team`. Each is the text as typed, `None` when empty. `priority` is text, not a number (R-1).
2. `DraftFields::of(item)` sets them from `item.fields`: `queue` and `assignee` as read, `priority` as `item.fields.priority.map(|p| p.to_string())`. An absent field, including an invalid one, is `None`.
3. `VERSION` becomes 2. `fields_value` writes `queue`, `priority` and `assignee` for a ticket, each as a JSON string or `null`, sorted with the rest. `FileFields::Ticket` gains the three as `Option<String>`, and `From<FileFields>` copies them.
4. `decode`: a version above `VERSION` is `NewerFormat { version }`; version 1 and version 2 are read with `FileFields`; any other version is `Damaged`. A version 1 ticket has none of the three keys, and serde reads a missing `Option` field as `None`, so it decodes with the three absent (R-2). Nothing is written by a decode; `encode` always writes `VERSION`, so the draft's next write by its claim holder writes version 2, as the D2 rule says. A version 1 file that cannot be read in full is `Damaged` and kept as it is.
5. `compare::Field` gains `Queue`, `Priority` and `Assignee` after `Team`, and `FIELDS` holds the eleven in the order Title, Type, Status, Project, Team, Queue, Priority, Assignee, Deps, Parent, Body; `value` gives each as `Value::Optional`.
6. `export::markdown` writes `queue` and `assignee` as optional text and `priority` as a YAML integer when its text is a priority (Part B item 3), otherwise as text, and `null` when absent (R-3).
7. The desktop's exhaustive uses take the three in the same task, with no other change of behaviour: `model/review.rs` (`normalized` and `take` treat them as Project is treated), `view/draft_comparison.rs` (`field_name` gives "Queue", "Priority" and "Assignee"; `field_value` gives the text or "none"; `NAMED` gains them after Team), and every literal that builds a ticket draft (E-1).

## Part B: The Sheet's Fields (Contracts 1 and 2)

In `model/edit/fields.rs`:

1. `Field` gains `Queue`, `Priority` and `Assignee`; `Field::TICKET` is Title, Type, Status, Project, Team, Queue, Priority, Assignee. `suggested()` is true for Type, Status, Project, Team, Queue and Assignee.
2. `value` reads each of the three as Project is read (`""` when absent); `with_value` stores the typed text exactly, and an emptied field as `None` (R-27's rule).
3. `pub(crate) fn priority_of(text: &str) -> Option<u32>`: `Some` exactly when `text` is `0`, or a digit from 1 to 9 followed by at most nine digits, and its value is at most `PRIORITY_MAX`. No sign, space, leading zero or other character (R-4).
4. `pub(crate) fn invalid_message(fields: &DraftFields, field: Field) -> Option<&'static str>`, for a present value only: a queue that `is_valid_queue` refuses gives `QUEUE_NOT_VALID`; a priority that `priority_of` refuses gives `PRIORITY_NOT_VALID`; an assignee that `is_valid_identity` refuses gives `ASSIGNEE_NOT_VALID`. The copy:
   - `QUEUE_NOT_VALID`: "A queue cannot hold a control character."
   - `PRIORITY_NOT_VALID`: "A priority is a whole number from 0 to 2147483647, with no sign, space or leading zero."
   - `ASSIGNEE_NOT_VALID`: "An assignee is a name and an email address, as in Ada Lovelace <ada@example.com>."
5. `missing(fields)`, the save gate's reason, gives the first required message in the sheet's order, then the first invalid message in the sheet's order. It keeps its name (R-5).
6. `Suggestions` gains `queue` and `assignee` sets. `of_open_rows` adds each open or closing row's queue, as it adds its project. `pub(crate) fn add_identities<'a>(&mut self, rows: impl IntoIterator<Item = &'a TicketRow>)` adds every row's assignee and `closed_by`, whatever its lifecycle. `add(Field::Assignee, value)` adds only a value `is_valid_identity` accepts (R-6). `offered` is unchanged and works for both.
7. `pub(crate) const FILE_VALUE_NOT_VALID: &str = "The file's value is not valid; see Problems."` (Part D item 4).

## Part C: Writes (Contract 3)

1. `Intent::TicketSave` and `Intent::TicketCreate` gain `fields: TicketFieldsWrite`, the library type, as they already hold `RelationshipWrite`. `Intent::build` passes it as `TicketSaveInput.fields` and `TicketCreateInput.fields` in place of `Default::default()`.
2. In `model/drafts/save.rs`, `pub(crate) fn fields_write(mine: &DraftFields, base: Option<&DraftFields>) -> Option<TicketFieldsWrite>`. With a base (a save): each field is `parent_write`'s rule over the two values: `Unchanged` when mine equals the base's, `Clear` when mine is `None`, `Set` otherwise; a priority's `Set` carries `priority_of(text)`. Without a base (a create): `Set` for each present field, `Unchanged` for each absent one, never `Clear`. `None` when a priority to be set is not `priority_of`'s, which the save gate rules out before any send (R-7). Fields of a document or comment give `TicketFieldsWrite::default()`.
3. `save_intent` sets `fields: fields_write(fields, Some(&base.fields))?`, and `create_intent` `fields: fields_write(fields, None)?`.
4. `shown_new_item` fills `fields` from the draft: `queue`, `assignee`, and `priority` through `priority_of`; `worker` and `worker_since` `None`.
5. Nothing sends `worker` or `worker_since`; `TicketFieldsWrite` has neither.
6. A save of a priority leaves a verified base: `priority_of` accepts only the text `u32::to_string` writes, so the item read back gives `DraftFields::of` the same text and `base_after_save` adopts it (R-4).

## Part D: The Sheet's Rows (Contract 1)

In `view/item/sheet/ticket.rs` and `view/item/sheet/fields.rs`:

1. New rows: `QUEUE = Row::new("sheet-queue", "Queue")`, `PRIORITY = Row::new("sheet-priority", "Priority")`, `ASSIGNEE = Row::new("sheet-assignee", "Assignee")`, `WORKER = Row::new("sheet-worker", "Worker")`, `SINCE = Row::new("sheet-since", "Since")`.
2. `ticket_rows`' table gains Queue (`"item-queue"`, `ChipField::Queue`, `Field::Queue`, `&item.fields.queue`), Priority (`"item-priority"`, `ChipField::Priority`, `Field::Priority`, the priority as text) and Assignee (`"item-assignee"`, `ChipField::Assignee`, `Field::Assignee`, `&item.fields.assignee`) after Team, drawn as the others are: a control while editing, else read-only with `named_value`. Then, only when `item.fields.worker` is present, a read-only Worker row (`"item-worker"`, focus `ChipField::Worker`'s) and a read-only Since row (`"item-since"`, `item.fields.worker_since` as given, no focus of its own), before the relationship rows.
3. `ids`: Queue `("sheet-queue-input", "sheet-queue-required", Some("sheet-queue-suggestion"))`, Priority `("sheet-priority-input", "sheet-priority-required", None)`, Assignee `("sheet-assignee-input", "sheet-assignee-required", Some("sheet-assignee-suggestion"))`. `field_of` maps `ChipField::Queue`, `Priority` and `Assignee` to their fields. `control_row`'s message is `required_message(meta, field).or_else(|| invalid_message(meta, field))`, shown and bordered as the required message is.
4. The file's invalid value: for Queue, Priority and Assignee, while the item as read holds that field's problem (`invalid_queue`, `invalid_priority`, `invalid_assignee`) and the row's shown value is empty, the row shows `FILE_VALUE_NOT_VALID` under its value or control, with the id `sheet-queue-file-problem`, `sheet-priority-file-problem` or `sheet-assignee-file-problem` (R-8). Typing a value replaces the file's value at save; leaving the field empty keeps it (Part C item 2). The Problems section is unchanged.
5. `take_loaded_tickets` also adds the item's own queue and assignee as read, `add_identities` over the same rows, and the author of each comment the item view holds (`self.model.comments()`, whose `rows()` are the loaded `CommentListDto`, as `view/item/discussion/jump.rs:61` reads them), through `add(Field::Assignee, …)` (R-6). For Cycle 04: a definition's queue joins through `Suggestions::add(Field::Queue, Some(name))` in this method.
6. `TicketRow` gains `queue: Option<String>`, `assignee: Option<String>` and `closed_by: Option<String>`, set in `from_item` from `item.fields` and `item.closure` (Part F uses the first two).

## Part E: Chips (Contract 5, decision 1)

In `view/item/chips.rs`:

1. `ChipField` gains `Queue`, `Priority`, `Assignee` and `Worker`, after `Team`; `FIELDS` becomes `[Self; 14]` in the order Type, Status, Project, Team, Queue, Priority, Assignee, Worker, Parent, WaitingOn, Author, Date, Updated, All. `key()`: "Queue", "Priority", "Assignee", "Worker". `id()`: `chip-queue`, `chip-priority`, `chip-assignee`, `chip-worker`.
2. `chips()` pushes, after Team and only when present, `Chip::new(ChipField::Queue, queue)`, `Chip::new(ChipField::Priority, priority.to_string())`, `Chip::new(ChipField::Assignee, display_name(Some(assignee)))` and `Chip::new(ChipField::Worker, display_name(Some(worker)))`.
3. Each opens the sheet with its row focused, as Project's does: Queue, Priority and Assignee through `field_of`, Worker through its focus handle, which the Worker row tracks.

## Part F: The List's Filters (Contract 6, decision 2)

1. In `model/tickets.rs`, `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub(crate) enum FieldChoice { #[default] Any, Value(String), Absent }` with `pub(crate) fn admits(&self, value: Option<&str>) -> bool`: `Any` admits everything, `Value(v)` exactly `Some(v)`, compared exactly (Cycle 01 K-3), `Absent` exactly `None`. `TicketQuery` gains `queue: FieldChoice` and `assignee: FieldChoice`, both `Any` by default; `narrowed()` is also true when either is not `Any`.
2. `listed_under` also requires `query.queue.admits(row.queue.as_deref())` and `query.assignee.admits(row.assignee.as_deref())`. So the new filters act as readiness does: the segments' counts ignore them, `elsewhere` counts the text's matches they leave out, and nonconforming and unreadable rows pass them (R-9).
3. In `model/ticket_view.rs`, `pub(crate) fn filter_values(rows: Option<&[TicketRow]>, value: fn(&TicketRow) -> Option<&str>, chosen: &FieldChoice) -> Vec<String>`: the distinct values of the conforming rows, whatever their lifecycle, sorted, with the chosen `Value` added when no row has it (R-9).
4. The Workspace gains `set_queue(&mut self, choice: FieldChoice, cx)` and `set_assignee(…)`, which change the query as `set_readiness` does; `clear_filters` and `show_all` also set both to `Any`.
5. The filter bar gains `queue_menu` and `assignee_menu`, drawn after `readiness_menu` and before the find input, each as `readiness_menu` is: a small ghost `Button` (`filter-queue`, `filter-assignee`) with an icon, the chosen word when a choice is made, a tooltip, an accessibility label, and a `dropdown_menu` of checked items. The copy, in `filter_bar.rs` beside the readiness copy:

| | Queue | Assignee |
| --- | --- | --- |
| First item, `Any` | "Any queue" | "Anyone" |
| One item per value | the queue | the identity |
| Last item, `Absent` | "No queue" | "Unassigned" |
| Button word | none for `Any`; the queue; "No queue" | none for `Any`; `display_name` of the identity; "Unassigned" |
| Accessibility label | "Queue: any", "Queue: <queue>", "Queue: none" | "Assignee: any", "Assignee: <identity>", "Assignee: none" |
| Tooltip | "Show the tickets of one queue" | "Show the tickets assigned to one person" |

The icon is one the desktop's assets already load (Unverified 2).

## Part G: Documents (Contract 9)

The amendments are written on the ticket branch in the style of the existing ones ("Amended <date> by <Cycle> (<slug>, `<id>`): …"), merged by `ticket close`:

- **D-1, the desktop RFC** (`docs/RFC/desktop-information-architecture-and-editor.md`): in "Rich-text and source contract", after "metadata has named controls in both modes", that a ticket's named controls include Queue, Priority and Assignee, with Worker and Since shown read-only, and the checks before a save; in the ticket list paragraph, the queue and assignee filters; in "Drafts, saves and external changes", that draft files are version 2 and a version 1 file is read and written back as version 2.
- **D-2, the D3 design** (`docs/plans/2026-10-24-wave-03-desktop-03-rich-text-and-source-authoring-design.md`): the details-sheet table (`:1196-1209`) gains the five rows; "Named controls in the details sheet" (`:1857-1878`) names the three fields, their checks and their suggestions; decision 14's "every other front-matter key" and R-57's "distinct values on the tickets the desktop has loaded" each get a dated note that this Cycle adds the three named fields and identity suggestions from comments; the chips' list gains the four chips.
- **D-3, the Implementation Queues RFC** (`docs/RFC/implementation-queues.md`, "Desktop"): a dated note that queues from definitions join the suggestions when the later of Cycles 02 and 04 lands, through `Suggestions::add`.
- **D-4, the Wave 07 document**: Cycle 02's boxes are ticked through `manyhands-documents` after the close, with the owner's go-ahead and after telling the Cycle 04 session.

## Testing

AGENTS.md's Testing Strategy holds: desktop tests test behaviour (model state, actions, enablement, what a service receives), never appearance; the cheapest layer first; one table per function; no real waits. Only the fast tier runs: every path is under `src/desktop/`, `src/drafts/`, `tests/drafts/`, `tests/fixtures/drafts/` or `docs/`, none in AGENTS.md's SSH table.

| Part | Layer | Tests |
| --- | --- | --- |
| A | library unit (`src/drafts/*_tests.rs`), `tests/drafts` | a ticket draft with the three round-trips through `encode` and `decode`; `DraftFields::of` reads them, an invalid one as `None`; the comparison table with the three; export writes them, an invalid priority as text; the new golden `v2-*` files round-trip; each `v1-*` file decodes (a ticket with the three absent) and encodes as version 2; a version 3 file is newer and survives the store |
| B | desktop model (a new `model/edit/fields_tests.rs`) | one table of `priority_of`; one table of `invalid_message` and `missing` (an invalid value after a missing required one); `with_value` and `value` for the three; one table of `Suggestions` (queues from open rows, identities from every row's assignee and closer, an invalid identity dropped, a closed ticket's queue left out) |
| C | desktop model (`model/drafts/save_tests.rs`, `create` tests) | one table of `fields_write`: unchanged, changed, emptied, an invalid base kept (base `None`, mine `None`: `Unchanged`), a create with and without values, a priority that is not a number; `shown_new_item` carries the three |
| D | desktop view (`view/item/sheet/fields_tests.rs`, `sheet_tests.rs`) | each of the three set and cleared through the sheet and saved to the file; an invalid priority and assignee block Save with their message and nothing is written; a file's invalid assignee shows the note and a save of another field keeps it in the file; the suggestions offered under Queue and Assignee, a comment's author among them; Worker and Since shown read-only only with a worker record; a new ticket created with the three |
| E | desktop view (`view/item/header_tests.rs`) | the four chips when present and absent otherwise; each opens the sheet focused on its row |
| F | desktop model (`model/ticket_view_tests.rs`, `model/tickets_tests.rs`) and one view test (`view/tickets_tests.rs`) | the table of `derive` with queue and assignee choices (exact value, `Absent` admitting an invalid value, nonconforming rows passing, `elsewhere`); `narrowed`; `filter_values` keeping a chosen value no row has; the menus choose, label and reset with Clear filters |
| G | — | the static gates; the documents read against Contract 9 |

## Named Edits To Pre-Existing Tests

- **E-1** (compile only): every existing test literal or exhaustive pattern of `DraftFields::Ticket`, `Intent::TicketSave`, `Intent::TicketCreate` and `TicketRow` gains the new fields as absent (`None`, `TicketFieldsWrite::default()`), with no assertion changed. Includes the test-support builders (`src/drafts/schema_tests.rs` `ticket_fields` and `ticket_draft`, `test_support/drafts.rs`, `view/harness.rs`).
- **E-2**: `tests/drafts/format.rs` `golden_files_decode_and_encode_to_the_same_bytes` round-trips the new `v2-ticket.json`, `v2-document.json` and `v2-comment.json`; its module comment names the version 2 format and the version 1 reader.
- **E-3**: `tests/fixtures/drafts/v2-ticket.json` (the newer-format case) becomes `v3-ticket.json` with `"version": 3`; the name `v2-ticket.json` then holds the new golden ticket (E-2).
- **E-4**: `tests/drafts/format.rs` `a_newer_version_is_reported_with_its_number` reads `v3-ticket.json` and expects `NewerFormat { version: 3 }`.
- **E-5**: `tests/drafts/access.rs` `damaged_and_newer_files_survive_the_store_byte_for_byte` uses `v3-ticket.json` and expects `NewerFormat { version: 3 }`.
- **E-6**: `view/drafts_tests.rs` `NEWER` holds `"version": 3`.
- **E-7**: `src/drafts/export_tests.rs:73` expects ten keys, and the test checks the three new ones.
- **E-8**: `src/drafts/compare_tests.rs` `every_field_of_a_ticket_is_compared_in_a_fixed_order_with_the_body_last` and `each_change_is_told_apart_per_field` expect the eleven fields, the three with `Change::None`.
- **E-9**: `model/drafts/save_tests.rs` `a_ticket_save_carries_its_fields_its_observation_and_its_relationship_writes` destructures `fields` and asserts it is `TicketFieldsWrite::default()` for a ticket whose three fields did not change.
- **E-10**: `view/item/sheet/fields_tests.rs` `suggestion_id` gains Queue and Assignee in place of `unreachable!()` for them.

Task 0 sweeps for others (by compiling the test targets and by grep for the patterns of E-1 to E-10); each is logged as E-11 onwards with its reason, under the owner's test-edit approval. An edit that removes, weakens or reverses an assertion's intent stops for the owner.

## Document Amendments

D-1 to D-4, Part G.

## Rulings

- **R-1: priority is text in the draft.** The session and the draft hold what was typed, so an invalid entry stays visible with its message and survives a crash; the sheet's input is set from the session's value each frame (`sync_controls`), so a value the session cannot hold would be overwritten as it is typed. Cost if wrong: a numeric draft field later, a version 3.
- **R-2: version 1 is read with the version 2 types.** The three keys are `Option`, so a version 1 ticket reads with them absent; no separate version 1 type. A version 2 file missing them also reads with them absent rather than as damaged. Cost if wrong: a damaged version 2 file is read as one with no fields set; nothing writes such a file.
- **R-3: export keeps an invalid priority as text.** The export is for recovering typed text, so it keeps what was typed; a valid one is an integer, so the exported file reads as the field. Cost if wrong: an exported invalid priority reads as `invalid_priority` if placed in a repository.
- **R-4: a priority's text has one form.** `priority_of` refuses a sign, a space and a leading zero (`01`), which the CLI's `--priority` accepts as digits (Cycle 01 decision 7), because a save is confirmed by reading back exactly the submitted fields (Baseline Fact 10): `01` would be saved as `1` and leave the tab's base unverified. Cost if wrong: a person types `07` and is told to write `7`.
- **R-5: `missing` keeps its name** and also gives the first invalid value's message; its callers (`save_view.rs`, `view/create.rs`) need no change. Cost if wrong: a name that says less than it does.
- **R-6: identity suggestions.** "Comments' authors" are the authors of the comments loaded for the ticket being edited, the one comment list the sheet has; only values `is_valid_identity` accepts are offered, since the library refuses any other assignee. Queues come from open and closing tickets, as Project's do (R-57); identities from every loaded ticket, since a closer is on a closed ticket. Cost if wrong: an identity known only from another ticket's comments is not offered (Cycle document K-3).
- **R-7: the save gate guards `fields_write`.** A priority to be set that is not a number makes `fields_write` `None`, so no command is built; the gate refuses such a save before any send (Baseline Fact 9). Cost if wrong: a save that does nothing, which a test of the gate rules out.
- **R-8: an invalid file value is shown as empty with a note.** The item carries `None` for it (Baseline Fact 11); the note points to Problems, which names it. Cost if wrong: the sheet cannot show the raw value; the source view can.
- **R-9: filter choices.** Each menu lists the distinct values of every loaded conforming ticket, whatever the lifecycle, sorted, and keeps a chosen value that no ticket has any more so it can be unchosen; `Absent` admits a ticket whose field is invalid, as the library's `--no-queue` does. Cost if wrong: a long menu in a repository with many queues.
- **R-10: Worker and Since show the record as the library gives it**: the worker's identity, and `worker_since` in `closed_at`'s format, as the closure sentence shows `closed_at`. Cost if wrong: a time not in local form, as the closure's is today.

## Known Limits

The Cycle document's K-1 to K-7.

## Unverified

1. The full list of test sites E-1 touches: Task 0 compiles the test targets and records each site.
2. The filter icons: two icon names that `DesktopAssets` already loads, chosen in Task 6 from the item icons or the Kit's default set.
3. The module paths of the tests named here (`drafts::…::tests`, `desktop::…`): Task 0 confirms each.
4. How the release build for the owner's on-screen check is pointed at a throwaway data directory, away from the owner's registry: plan Task 8 reads it from the source before the build.

## Alternatives Rejected

- **No draft-version change** (serde ignores unknown keys): an older build would read a new draft and drop the three on its next write, without saying so.
- **The three outside `DraftFields`**: dirty tracking, restore, the comparison and the review all work on `DraftFields`; a second store would need each of them twice.
- **A Kit `NumberInput` for priority** (decision 4): stepping rules from empty and at the limits, for no gain over a checked text field.
- **Multi-choice filters** (decision 2).

## Risks

- The compile edit of E-1 is wide (Baseline Fact 16); Task 1 makes it in one commit, and each site gains only absent values.
- vh-j39te also changes the draft file. If this Cycle lands first, vh-j39te adds its keys in version 3, or in version 2 if no release has carried version 2; a note is left on it at approval.

## Review Record

The Cycle document's Review Record holds the rows for this design.
