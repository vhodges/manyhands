---
id: 01M91GF6ENP0AAKAXJM6HA4HW8
title: 'Wave 07 Cycle 01 Design: Ticket Fields'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 01 Design: Ticket Fields

Ticket: vh-9h0d1 (`01M91AKV7NSDNE44YMYNP7WHWW`). Cycle document: [Wave 07 Cycle 01](../Cycles/wave-07-cycle-01-ticket-fields.md). Plan: [Cycle 01 implementation plan](2026-12-04-wave-07-cycle-01-ticket-fields-implementation.md).

Status: **approved**, 2026-12-04 (Cycle document decision 11): revision 4 (`8e2e1c66`), with the approval's edits in revision 5 (the status) and the closure's in revision 6 (the status). Revision 1 (`cfe8db8a`) had two independent reviews, and revisions 2 (`cbd8f222`) and 3 (`857b11ff`) a scoped re-review each (Review Record); revisions 4 to 6 have not been independently reviewed. Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the final review. Implementation: **done**: the owner approved the review on 2026-12-05, and the ticket was closed and merged on 2026-12-05 at `831efe63`. The execution ledger `docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md` records each task, the rulings made in execution (X-1 to X-10) and the named edits added in execution (E-14 to E-16).

## Intent And Approval Boundary

This design says how the Cycle document's Required Contract is built: where the five keys are read, how a write sets them, what the index stores, how the filter and the orders work, and what reads print. It settles the mechanisms the RFC leaves to planning as rulings (R-n), each with its cost if wrong, and lists every edit to a pre-existing test (E-n) and every document amendment (D-n). The contract itself is the Cycle document's; where this design and that document disagree, the Cycle document governs and this design is corrected.

## Conventions

- File references are to the ticket branch at `9abc4f72`, which is `origin/main` `cb3721d7` merged. Line numbers drift; a step finds its site by the quoted text, not the number.
- "The five keys" are `queue`, `priority`, `assignee`, `worker` and `worker_since`. "The three fields" are `queue`, `priority` and `assignee`, the ones people set.
- "Absent" means the key is missing or `null`, or its value is invalid (Contract 1).

## Baseline Facts

1. A ticket's struct fields are `id, title, ticket_type, status, project, team, closed_at, closed_by, body` and `unknown: Mapping` (`src/canonical.rs:175-186`). Every other key, the relationship keys included, stays in `unknown` in file order.
2. `pub const RELATIONSHIP_KEYS: [&str; 3] = ["slug", "parent", "deps"]` (`src/canonical.rs:194`). `ticket_relationships(&Ticket) -> TicketRelationships` (`:255`) reads them from `unknown`, treats null as absent, and records an invalid value as a `RelationshipProblem { code, detail: Option<ItemId> }` while the ticket stays conforming (`:196-253`). `the_relationship_keys_stay_in_the_unknown_mapping` (`tests/canonical_foundation.rs:1473`) pins the constant.
3. The owned-key table: `TICKET_KEYS: [&str; 10]` = title, type, status, project, team, closed_at, closed_by, slug, parent, deps (`src/canonical/metadata.rs:80-91`). `is_owned_key` (`:97`) refuses a `metadata` patch key (`invalid_input`); `is_never_unknown` (`:106`) refuses a `--metadata` key (`usage_error`, `src/bin/manyhands-cli/parse.rs:244-262`). Both read `TICKET_KEYS` for a ticket only.
4. `UnknownMetadata::from_ticket` (`src/repository/discovery.rs:284`) and `remove_relationship_keys` (`src/repository/read/items.rs:1147`) take only `RELATIONSHIP_KEYS` out of a ticket's `unknown_metadata`.
5. `closed_at` is parsed by the private `parse_time` (`src/canonical.rs:1258`): a YAML string, RFC 3339, offset UTC. `closed_by` accepts any non-empty string (`optional_item_string`). The identity rule closest to the RFC's is `CommentAuthor::parse` (`src/repository/comment_publication.rs:185-210`): at most 256 bytes, `name <email>` split at the first `" <"`, each part non-empty with no `<`, `>`, control character or surrounding whitespace, an `@` in the email, and a `git2::Signature` round trip.
6. YAML (`serde_yaml` 0.9.34): a plain `1`, `+1`, `0x1` and `0o1` are the integer 1; `"1"` and `01` are strings; `1.0` is a float. `Value::as_u64` is `None` for a float, a negative number and a string.
7. `serialize_item` (`src/canonical.rs:979`) writes `unknown` first, in its order, then the struct fields in a fixed order, then `manyhands_managed` and `manyhands_kind`.
8. `apply_ticket_write_options` (`src/repository.rs:246-267`) writes `slug`, then `parent`, then `deps` into `unknown` with `IndexMap` insertion (a replaced key keeps its place, a new one is appended), and applies the `metadata` patch last.
9. `TicketWriteOptions { deps, parent, slug, metadata }` (`src/repository.rs:868`) with `RelationshipWrite<T> { Unchanged (default), Clear, Set(T) }` (`:851`). `TicketDraft` holds the six struct fields a save replaces (`:823`).
10. `TicketCreateInput` and `TicketSaveInput` (`src/repository/mutation/bind/ticket.rs:47-76`) carry `metadata: MetadataPatch` as their own field. `TicketBinding` keeps the patch outside `options` and merges it in `write_options()` (`:297-302`), because "a patch kept in `options` is lost on re-entry" (vh-4wqvr, review round 1). `holds()` (`:322`) builds the intended file through `write_options()`. `validate()` (`:377`) refuses a bad patch with `invalid_input` before anything is read.
11. The request digest names every binding field (`fields`, `bind/ticket.rs:838-913`); `metadata_field` (`bind/mod.rs:880-887`) adds `metadata` only when the patch is not empty, so a request without one digests as it did before (vh-4wqvr R-2). `FieldValue` has `Absent, Null, Text, Bytes, List, Flag` (`src/repository/mutation/identity.rs:127-138`); even `Absent` changes a digest, since the field's name and tag are hashed. `requests_without_metadata_digest_as_before` (`src/repository/mutation/digest_compat_tests.rs:61`) pins the digests of requests without the patch as hex.
12. The CLI's create allows `item_id, title, type, status, body, project, team, deps, parent, initials, metadata` and save `observation, title, type, status, body, project, team, deps, parent, metadata` (`src/bin/manyhands-cli/authoring.rs:401-404`, `:470-481`). `InputObject::tristate` gives `Missing`, `Null` or `Value(String)` (`input.rs:186`). Create takes `project` and `team` as strings only. The input schemas are closed (`schemas/input/v1/ticket_create.schema.json`, `ticket_save.schema.json`), and the test schema checker supports `"integer"` and `minimum` (`tests/support/schema.rs:17`, `:121`) but no `maximum`.
13. The desktop's ticket save builds `TicketSaveInput` with `metadata: Default::default()` (`src/desktop/services/requests/build.rs:226-240`).
14. `discovered_items` has `ticket_type, status, project, team, closed_at INTEGER` in its base table and `closed_by`, `unknown_metadata`, `slug` from `ITEM_READ_COLUMNS: [(&str, &str, &str); 4]` (`src/repository/discovery.rs:2629-2643`, `:3102-3107`). `migrate_item_read_schema` (`:3192`) adds each missing column with `ALTER TABLE … ADD COLUMN` and marks the repository `refresh_required` and its contexts dirty. The migration tests `a_migration_waits_for_one_in_progress_and_adds_only_what_is_still_missing` (`:3359`), `migrations_started_together_all_succeed` (`:3390`) and `migrating_twice_adds_each_item_read_column_once` (`:3443`) read `ITEM_READ_COLUMNS` through the helper `index_without_item_read_schema` (`:3303`, not itself a test), so a new entry is covered without an edit. `an_index_from_before_relationships_gains_them_is_marked_and_reads_as_stale` (`tests/read_items.rs:3805`) drops earlier columns and reads the index after its refresh.
15. `persist_context` (`src/repository.rs:8560`) inserts a row of 15 values; `persist_relationships` (`:8660`) writes `item_edges` and the relationship problems to `item_problems(item_id, code, detail)` under `relationship_problem_code_name` (`:8742`). `item_problems.detail` is "the item ID it is about, or NULL, and never text from the file" (`discovery.rs:3115-3116`).
16. A stored problem code maps back through `RELATIONSHIP_PROBLEMS: [ProblemCode; 5]` (`items.rs:203-209`); any other stored code reads as `unknown_problem`. `each_relationship_problem_is_stored_under_its_registry_string` (`items_tests.rs:601`) asserts that the mapped relationship codes equal `RELATIONSHIP_PROBLEMS`. `relate()` (`items.rs:1789-1820`) appends the computed problems (`relationship_not_a_ticket`, `dependency_cycle`, `parent_cycle`) after `Relationships.problems`, in a list and in `show`, and `same_indexed_metadata` compares the whole list. `ProblemCode` is a registry with public name, stored name and guidance (`src/results.rs:829-840`); `problem_codes_have_unique_snake_case_strings_and_fixed_guidance` (`src/results_tests.rs:1053`) pins the whole list, `stored_problem_codes_map_to_the_registry` (`:1015`) the stored names, and `tests/read_contract.rs:1220`, `:1361` require `schemas/v1/problem.schema.json` and `index_problem.schema.json` to enumerate exactly `ProblemCode::ALL`.
17. `index status` lists the `problems` table only (`presented_problems`, `items.rs:1285-1321`), so relationship problems appear on items and never in `index status`.
18. `StoredItem` (`items.rs:259-275`) is the row read model; `stored_items` (`:1055`) selects it; `StoredItem::observed` (`:328`) builds the same row from an `ObservedItem`; `ObservedItem` is assembled at `discovery.rs:1266-1312` with `relationships: canonical::ticket_relationships(ticket)`.
19. `ticket show` builds its item from the file: `dto.project = ticket.project; dto.team = ticket.team;` (`items.rs:1910-1913`), and `same_indexed_metadata` (`:1919-1934`) compares the file's item with the index's field by field to decide whether the index is behind.
20. `ItemDto` (`src/repository/read/dto.rs:535`) derives `Serialize` only and not `Default`; it is built as a literal at about 60 sites, most of them desktop tests. `schemas/v1/item.schema.json` is closed and requires all 24 properties (`:7`).
21. `TicketFilter` (`items.rs:82-92`): `status`, `ticket_type`, `project`, `slug: Option<String>`, `closure`, `readiness`, `metadata: Vec<MetadataMatch>` (all must hold). No team filter. `matches` (`:134`) runs in Rust over each row. `list_tickets` (`:2565`), `ticket_readiness` (`graph.rs:1086`) and `ticket_plan` (`graph.rs:1249`) take it; the desktop builds `TicketFilter::default()` only (`src/desktop/model/tickets.rs:126`, `src/desktop/view/item/relations_edit/picker.rs:104`).
22. `ticket_list_order` (`items.rs:1498-1502`) sorts by `(Reverse(activity_at), id)`. `Tickets::list` (`graph.rs:908-917`) applies it for `ticket_readiness`, `ticket_children` (`:1209`) and `find_tickets_by_slug` (`:1322`). `TicketGraph::plan` (`graph.rs:685-709`) puts each batch in ID order; `ticket_plan` filters each batch afterwards and keeps batch numbers; `critical_path` (`:722`) breaks ties by lowest ID.
23. The CLI parses with clap 4; the root sets `args_override_self(true)` (`parse.rs:59`), so a repeated option keeps its last value (`repeated_flags_and_values_keep_the_last_value`, `parse_tests.rs:330`), and only `--metadata` is `ArgAction::Append`, chosen by name (`parse.rs:98-103`). `FILTER = [REPO, STATUS, TYPE, PROJECT, METADATA]` serves ready, blocked and plan; `TICKET_LIST` adds `--closure`, `--slug`, `--ready`, `--blocked` (`catalog.rs:173-196`). `ticket_filter` (`dispatch.rs:44-75`) maps the flags.
24. Human `item_show` prints `Slug:`, `Type:`, `Status:`, `Project:`, `Team:` with `-` for an absent value, then one `Metadata:` line per key in byte order, then the closure (`src/bin/manyhands-cli/human.rs:366-400`). `content_show_escapes_metadata_but_preserves_requested_body_bytes` (`human_tests.rs:448`) expects the `Metadata:` lines right after `Team:`.
25. The contract fixture's TICKET_A carries `priority: 2` and `labels: [one, two]` (`tests/support/items.rs:287`). It reaches `unknown_metadata` in `tests/fixtures/read_v1/ticket_list.json`, `ticket_show_relationships.json` and `tests/fixtures/cli_v1/cli_ticket_list.json`; `lists_carry_closed_by_and_unknown_metadata_and_open_no_item_file` (`tests/read_items.rs:915`, its fixture at `:898`) asserts `{"labels": ["one", "two"], "priority": 2}`. `tests/read_characterization.rs:127` writes `priority: {index % 5}` and asserts nothing about it.
26. The skill trees `skills/` and `.agents/skills/` are separate copies that already differ in places (`.claude/skills` links to `.agents/skills`); `tests/cli/skills.rs` checks only `skills/`: every flag a skill shows is in the catalog (`skill_commands_are_catalogued`, `:215`) and every `json schema=…` block validates (`skill_json_examples_match_their_input_schema`, `:258`). `skills/manyhands-overview/references/errors-and-exit-codes.md:25` lists the ticket keys `--metadata` refuses.
27. The inputs are built as literals in production at `src/bin/manyhands-cli/authoring.rs:446` (create) and in its save beside it, and at `src/desktop/services/requests/build.rs:226` (save) and `:292` (create); in test support at `src/repository/comment_publication_tests.rs:2127`, among others.
28. `catalog_publishes_only_the_available_verbs_options_and_requirements` (`src/bin/manyhands-cli/catalog_tests.rs:203`) pins the option sets of `ticket list`, `ready`, `blocked` and `plan`. The help goldens `tests/fixtures/cli_v1/help_root.json`, `help_resource_ticket.json` and `help_ticket_list.json` hold those options and their summaries (`help_root_text.txt` lists verbs only), checked by `tests/cli/help.rs` (`human_help_is_identical_at_small_and_large_columns_and_matches_root_golden`, `resource_and_command_help_have_scoped_goldens_without_data`) and `tests/cli/inventory.rs` (`every_verb_s_own_help_answers_with_its_catalog_options`).
29. `serde_yaml` also reads `0b1` as 1 and `-0` as 0. An integer from 2^64 up to below 2^128, or from -2^127 up to below -2^63, fails the whole front matter (it parses as a 128-bit integer, which its value visitor does not take); beyond those bounds it reads as a float (`de.rs:1099-1141`). clap refuses an option value `-1` before `validate` runs (no `allow_negative_numbers`); Rust's `u32::from_str` accepts `+1` and leading zeros. The test schema checker counts `1.0` as an integer (`tests/support/schema.rs:286-291`).
30. The `read_v1` ready and blocked goldens are compared again, with no update path, by `tests/cli/relationships.rs` `contract()` (`:56-93`).
31. Stored slugs are checked on read (`items.rs:1083-1089`), and a stored value that is not one gives `invalid_stored_data`. The desktop's `own_problems` (`src/desktop/view/item/details.rs:245-253`) shows every problem code that is neither a context code nor one of its relationship codes.
32. A save's re-entry test cannot tell a lost field from a kept one, because the first attempt already wrote the file; a create's retry after a lost result can, through `prepare_create` and `holds()` (vh-4wqvr's execution ledger, Task 10).
33. `persist_context` inserts with an explicit column list (`src/repository.rs:8589`), so a build without the five columns writes them as NULL, and `migrate_item_read_schema` marks the index once, when it adds a column. `same_indexed_metadata` makes `show` report such a row as behind.
34. `a_stored_relationship_row_that_discovery_could_not_have_written_fails_the_read` (`tests/read_items.rs:4180`) tampers a stored `slug` and reads it through list and `show`, expecting `internal_error`; `assert_corrupt_cached_metadata_is_rejected` (`tests/discovery_rebuild.rs:2280`) reads through `repository_snapshot`, which selects none of `slug`, `closed_by`, `unknown_metadata` or the new columns. `an_index_from_before_relationships_gains_them_is_marked_and_reads_as_stale` (`:3805`) uses the shared fixture `write_related_items` (`:3267`), whose tickets carry none of the five keys, and the helper `remove_relationship_schema` (`:3787`), which `processes_that_open_an_index_from_before_relationships_together_all_succeed` (`:3883`) shares. `equal_values` (`tests/cli/ticket_authoring.rs:192-212`) compares a fixed list of keys. `every_item_read` (`tests/read_boundary.rs:557`) is a helper that tests call. `src/desktop/model/drafts/create.rs:130` is a production `ItemDto` literal.

## Part A: Reading The Five Keys (Contract 1)

1. A new module `src/canonical/fields.rs`, declared from `src/canonical.rs` as `metadata` is, holds the reader and its forms. `canonical.rs` re-exports what other modules use.
2. `pub const FIELD_KEYS: [&str; 5] = ["queue", "priority", "assignee", "worker", "worker_since"];` sits beside `RELATIONSHIP_KEYS`, which does not change (R-1).
3. `pub fn ticket_fields(ticket: &Ticket) -> TicketFields` reads the five from `ticket.unknown`, which it leaves as it is:

```rust
pub const PRIORITY_MAX: u32 = 2_147_483_647;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TicketFields {
    pub queue: Option<String>,
    pub priority: Option<u32>,
    pub assignee: Option<String>,
    pub worker: Option<WorkerRecord>,
    /// At most one per code, in the order queue, priority, assignee, worker.
    pub problems: Vec<FieldProblemCode>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkerRecord {
    pub worker: String,
    pub since: OffsetDateTime,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldProblemCode { InvalidQueue, InvalidPriority, InvalidAssignee, InvalidWorker }
impl FieldProblemCode { pub const ALL: [Self; 4] = [/* in that order */]; }

pub fn is_valid_queue(text: &str) -> bool;
pub fn is_valid_identity(text: &str) -> bool;
pub fn is_valid_priority(value: u64) -> bool; // value <= PRIORITY_MAX
```

4. The forms (R-2 to R-5): `queue` a YAML string, non-empty, without a control character (a number or a list is invalid). `priority` a YAML integer that `as_u64` reads and that is at most `PRIORITY_MAX`. `assignee` a YAML string that is an identity. The worker record: `worker` a YAML string that is an identity and `worker_since` a YAML string that `parse_time`'s rules accept (RFC 3339, offset UTC), both present; otherwise `InvalidWorker` and `worker: None`. A key that is missing or `null` is absent with no problem; for the worker record, both missing or null is absent, and one of the two present alone is `InvalidWorker`.
5. An identity (R-4): at most 256 bytes; it ends with `>`; it splits at its first `" <"` into a name and an address; each is non-empty and holds no `<`, `>`, control character, or leading or trailing whitespace; the address holds exactly one `@`.
6. `FIELD_KEYS` joins `RELATIONSHIP_KEYS` wherever a ticket's `unknown_metadata` is made: `UnknownMetadata::from_ticket` and `remove_relationship_keys` take both lists out (R-1).

## Part B: Owned Keys (Contract 2)

`TICKET_KEYS` gains the five keys and becomes `[&str; 15]`; its doc comment says that `slug`, `parent`, `deps` and the five are read from the mapping. `is_owned_key` and `is_never_unknown` follow with no other change, so a ticket's `metadata` patch naming one is `invalid_input` and `--metadata` naming one is a `usage_error` with today's message. `DOCUMENT_KEYS` and `COMMENT_KEYS` do not change.

## Part C: Writing (Contract 3)

1. **The library input** (R-7). A new public type beside `TicketWriteOptions`:

```rust
/// What a ticket create or save does with `queue`, `priority` and
/// `assignee`. The default leaves all three as the file has them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TicketFieldsWrite {
    pub queue: RelationshipWrite<String>,
    pub priority: RelationshipWrite<u32>,
    pub assignee: RelationshipWrite<String>,
}
```

`RelationshipWrite`'s doc comment widens to "one key a ticket save writes into its front-matter mapping". `TicketWriteOptions` gains `pub fields: TicketFieldsWrite`. `TicketCreateInput` and `TicketSaveInput` gain `pub fields: TicketFieldsWrite`.

2. **Applying it.** `apply_ticket_write_options` applies `fields` after `deps` and before the `metadata` patch, in the order queue, priority, assignee: `Set` inserts the key (a string, or a YAML integer for the priority), so a key already there keeps its place and a new one is appended; `Clear` removes it with `shift_remove`; `Unchanged` leaves it. A value that is in the file and invalid stays as it is unless the request sets or clears that key.
3. **The binding.** `TicketBinding` keeps `fields: TicketFieldsWrite` as a field of its own beside `metadata`, taken from the input and never recomputed, and `write_options()` merges it into the options as it merges the patch, so re-entry keeps it and `holds()` sees it. Both `From` impls name it.
4. **Validation.** `validate()` checks each `Set` value against Part A's forms (`is_valid_queue`, `is_valid_priority`, `is_valid_identity`) and refuses a `Clear` on create; either is `Answer::stopped(ResultCode::InvalidInput)`, before anything is read.
5. **The digest** (R-8). A `fields_field(builder, &fields)` beside `metadata_field`, called after it in `TicketBinding::fields`: for `queue`, `priority`, `assignee` in that order, `Unchanged` adds nothing, `Clear` adds `field(key, FieldValue::Null)`, and `Set` adds `field(key, FieldValue::Text(…))`, the priority as its decimal text. A request that carries none of the three digests exactly as today.
6. **The CLI** (R-9). Create's allowed keys gain `queue`, `priority` and `assignee`; save's too. Create reads `queue` and `assignee` with `optional_string` and `priority` with a new `InputObject::optional_priority` (a JSON number that `as_u64` reads); `null` is a type error on create, as for `project`. Save reads `queue` and `assignee` with `tristate` and `priority` with a new `InputObject::tristate_priority`, mapping `Missing` to `Unchanged`, `Null` to `Clear` and a value to `Set`. Before the request is built the CLI checks each value with Part A's forms and fails with an `InputError` that names the field and the form, so human stderr says which field is wrong; the JSON answer is `invalid_input`, as for every input error. `worker` and `worker_since` stay out of the allowed keys, so either is `UnknownField`, `invalid_input`.
7. **Input schemas.** `ticket_create.schema.json` gains `queue` and `assignee` `{"type": "string"}` and `priority` `{"type": "integer", "minimum": 0}`; `ticket_save.schema.json` gains the same with `"null"` allowed. The upper bound is the CLI's and the library's check; the checker has no `maximum`.
8. **The other literals.** The desktop passes `fields: Default::default()` in its `TicketSaveInput` and `TicketCreateInput` (Baseline Fact 27), so its saves keep the five keys as the file has them (K-1), and its production `ItemDto` literal (`src/desktop/model/drafts/create.rs:130`) takes `TicketFieldsDto::default()`. The CLI's two literals take `Default::default()` in Task 4 and the parsed fields in Task 5. These are the only desktop production edits; E-9 also names the new field in desktop test literals.

## Part D: The Index And Show (Contract 4)

1. `ObservedItem` gains `fields: canonical::TicketFields`: `ticket_fields(ticket)` for a ticket, the default for a document.
2. `ITEM_READ_COLUMNS` gains `queue TEXT`, `priority INTEGER`, `assignee TEXT`, `worker TEXT`, `worker_since INTEGER` on `discovered_items` and becomes `[_; 9]`. The migration adds them and marks the index for refresh as it does for `slug`; nothing else changes in it (R-10).
3. `persist_context` writes the five values as read: the strings as text, the priority as an integer, `worker_since` as `closed_at` is written (R-5). An invalid value is stored as null.
4. The field problems go to `item_problems` beside the relationship problems, after them, with `detail` NULL and the stored names `invalid-queue`, `invalid-priority`, `invalid-assignee`, `invalid-worker` (R-6).
5. `ProblemCode` gains `InvalidQueue`, `InvalidPriority`, `InvalidAssignee` and `InvalidWorker` right after `InvalidSlug`, with these guidance texts: "Write the queue as one name without control characters, or remove it."; "Write the priority as a whole number from 0 to 2147483647, without quotes, or remove it."; "Write the assignee as Name <address>, or remove it."; "Give the worker record both worker, as Name <address>, and worker_since, as a UTC time, or remove both." `From<FieldProblemCode> for ProblemCode` sits beside the relationship mapping (`src/repository/read/mod.rs:429`). `RELATIONSHIP_PROBLEMS` does not change; a new `FIELD_PROBLEMS: [ProblemCode; 4]` beside it lists the four, and the stored-code read accepts a code from either, so a stored field problem reads back as itself. A twin of `each_relationship_problem_is_stored_under_its_registry_string` pins `FIELD_PROBLEMS`. Both problem schemas gain the four names.
6. `StoredItem` gains `fields: StoredFields { queue, priority, assignee, worker, worker_since }`. `stored_items` selects the five columns; `StoredItem::observed` fills them from the `ObservedItem`.
7. **Problems in one order on both paths** (R-20). The field problems join `Relationships.problems`, after the stored relationship problems, before `relate()` runs: in the stored read (each stored code from `item_problems`, in row order, which `persist` writes relationship problems first) and in `StoredItem::observed`, and in `show`, where `ReadSource::Parsed` (`items.rs:2294`) builds the item's `Relationships` from the file and adds `ticket_fields(ticket).problems` after them. `relate()` then appends the computed problems after both, so list and `show` give the same list.
8. `ticket show` sets the five fields from `ticket_fields(ticket)` read from the file, as it sets `project` and `team`. `same_indexed_metadata` compares `fields` too, so an index that has not seen a field change reads as behind; `worker_since` is compared as both paths print it, in whole seconds, so a sub-second value in the file never reads as behind.
9. **Stored values are checked on read** (R-21), as slugs are: a stored `priority` above `PRIORITY_MAX`, a stored `queue`, `assignee` or `worker` that fails its form, a `worker` without `worker_since` or the reverse, a negative stored `priority`, a stored `worker_since` that `timestamp()` cannot format, a stored field problem with a non-null `detail`, or any of the five on a document's row is `invalid_stored_data`.

## Part E: Filters (Contract 5)

1. **The library type** (R-11):

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketFilter {
    /// Each list is "any of"; an empty list is no condition.
    pub status: Vec<String>,
    pub ticket_type: Vec<String>,
    pub project: Vec<String>,
    pub team: Vec<String>,
    pub queue: PresenceFilter,
    pub assignee: PresenceFilter,
    pub priority: Vec<u32>,
    pub closure: ClosureFilter,
    pub slug: Option<String>,
    pub readiness: Option<ReadinessFilter>,
    /// Every one must hold.
    pub metadata: Vec<MetadataMatch>,
}

/// A condition on a field a ticket may lack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PresenceFilter {
    #[default]
    Any,
    /// The ticket has the field, with one of these values. An empty list
    /// is no condition, as `Any` is.
    AnyOf(Vec<String>),
    /// The ticket lacks the field.
    Absent,
}
```

2. **Matching.** A list condition holds when the list is empty or the ticket's value is in it; an empty list is no condition for every field, and `PresenceFilter::AnyOf(vec![])` is the same as `Any` (decision 8); a ticket without the field (a document's type, a ticket with no project) never matches a non-empty list. Comparison is exact and case-sensitive. A field with a problem is absent. The conditions are joined by "and", as today. This is the type Cycle 04's agent conditions reuse.
3. **The CLI.** New options `--team`, `--queue`, `--assignee` (`text`) and `--priority` (`number`), and the flags `--no-queue` and `--no-assignee`, join `FILTER` and `TICKET_LIST`. `OptionSpec` gains a `repeatable` marker (R-11), set for `--status`, `--type`, `--project`, `--team`, `--queue`, `--assignee`, `--priority` and `--metadata`; `parse.rs` takes `ArgAction::Append` from the marker in place of the name test. The summaries say "repeatable; any of", and `--metadata`'s keeps "repeatable; all must match".
4. **Usage errors**, in `validate` for the four ticket verbs: a `--priority` value that is not one to ten ASCII digits whose value is at most `PRIORITY_MAX` (decision 7; "--priority needs a whole number from 0 to 2147483647, written in digits."), checked on the text, not by `u32::from_str`; `--queue` with `--no-queue` ("--queue conflicts with --no-queue."); `--assignee` with `--no-assignee` ("--assignee conflicts with --no-assignee."). clap refuses `--priority -1` before `validate`, also as a `usage_error`. An empty `--queue ""` is accepted and matches no ticket, since no valid queue is empty (decision 8).
5. `ticket_filter` (`dispatch.rs`) reads each repeatable option with `try_get_many` into its list; `--no-queue` gives `PresenceFilter::Absent`, a `--queue` list `AnyOf`, neither `Any`.

## Part F: Order (Contract 6)

1. **The key** (R-13): `pub(super) fn ticket_priority_order(tickets: &mut [&StoredItem])` in `items.rs` sorts by `(priority.is_none(), priority, id)`, so tickets with a priority come first, smallest first, and ties and tickets without one go by ID. A unit table pins it (`ticket_priority_order_puts_priorities_first_then_ids`). Cycle 06 applies the same rule across repositories to the items' `priority` and `id` (Cycle document, Exclusions).
2. **Ready and blocked.** `Tickets` gains `list_by_priority(keep)`, the same as `list` with this order, and `ticket_readiness` uses it. `ticket_children` and `find_tickets_by_slug` keep `list` and the list order.
3. **The plan.** `ticket_plan` sorts each batch's IDs by the same key, through `by_id`, before it filters them; `TicketGraph::plan` and `critical_path` do not change, so batch numbers and the critical path are as today and the unplannable stay in ID order.
4. **`ticket list --order`** (R-14). `TICKET_LIST` gains `--order` with the values `changed|priority`, default `changed`; `--ready` and `--blocked` on `ticket list` take that order too, so the list order without `--order` (decision 6). The library gains `pub enum TicketOrder { #[default] Changed, Priority }` and `list_tickets_ordered(repo, filter, order)`; `list_tickets(repo, filter)` stays, as `list_tickets_ordered(…, TicketOrder::Changed)`, for the desktop and every other caller. With `Priority` the conforming tickets take Part F's order, and the nonconforming entries follow them by path as today.
5. The doc comments that state the old order (`graph.rs:1074-1076`, `dto.rs:475-478`) say the new one.

## Part G: Output (Contract 7)

1. **The item** (R-15). `ItemDto` gains `#[serde(flatten)] pub fields: TicketFieldsDto`, where

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TicketFieldsDto {
    pub queue: Option<String>,
    pub priority: Option<u32>,
    pub assignee: Option<String>,
    pub worker: Option<String>,
    /// In `closure.closed_at`'s format.
    pub worker_since: Option<String>,
}
```

so each JSON item has the five keys at its top level, null when absent, and a literal names one field (`fields: TicketFieldsDto::default()`). Documents and nonconforming entries have the default.

2. **The schema.** `schemas/v1/item.schema.json` gains the five properties, `["string", "null"]` and, for `priority`, `["integer", "null"]` with `minimum` 0, and lists them in `required`.
3. **Human `show`** (R-16, decision 9). For a ticket, `item_show` prints `Queue: …\nPriority: …\nAssignee: …\n` right after `Team:`, through `optional` (so `-` when absent) and the field escaping; then `Worker: …\nWorker since: …\n` only when `worker` is set; then the `Metadata:` lines and the rest as today. For a document it prints none of them.
4. **Help.** The new options and the `repeatable; any of` summaries reach the help output; E-11 updates the catalog test and the help goldens.

## Testing

AGENTS.md's Testing Strategy governs: each test at the cheapest layer, variations as rows of one table, no SSH case, no real waits. New tests:

| Acceptance | Test | Where | Layer |
| --- | --- | --- | --- |
| A1 | `each_form_of_each_field` | `src/canonical/fields_tests.rs` | library unit, table |
| A2 | `a_bad_field_value_is_a_problem_on_a_readable_ticket` (rows include a bad field beside a `deps` entry naming a document, so a computed problem follows the field problem in list and `show`, and a document with the five keys) | `tests/read_items.rs` | non-SSH integration (list and show through the index) |
| A2 | `each_field_problem_is_stored_under_its_registry_string` | `src/repository/read/items_tests.rs` | library unit |
| A2 | stored-value rows (R-21) in `a_stored_relationship_row_that_discovery_could_not_have_written_fails_the_read` | `tests/read_items.rs` | E-13 |
| A3 | rows in E-2 and E-3 | existing tests | — |
| A4 | `ticket_fields_are_set_cleared_and_kept` (create, a save setting each, a save clearing each, each asserting all three fields explicitly since `equal_values` does not compare them, a save without them keeping a bad value as written with its problem, a stale observation after another writer changed the same key answering `external_change`, a save that changes nothing answering `already_applied`), `ticket_field_inputs_are_refused` (table: each bad form, `null` on create, a float priority, `worker` and `worker_since` as inputs) | `tests/cli/ticket_authoring.rs` | CLI contract, no remote |
| A4 | `the_binding_refuses_bad_fields_before_reading` (library calls: a bad `Set` of each field, a `Clear` on create; each `invalid_input`, nothing written) | `tests/mutation_replay/bindings.rs` | non-SSH integration |
| A4 | `ticket_fields_keep_their_place_and_new_ones_follow` | `tests/local_authoring.rs` | library integration |
| A4 | `a_ticket_create_with_fields_retried_after_the_cache_is_lost`, the twin of `a_ticket_create_with_metadata_retried_after_the_cache_is_lost` (a create retried after its result was lost, which unlike a save's re-entry can tell a lost field: Baseline Fact 32; the re-entry path keeps `fields` by construction, Part C item 3) | `tests/mutation_replay/cache_loss.rs` | non-SSH integration |
| A5 | `requests_with_fields_digest_each_only_when_present` | `src/repository/mutation/digest_compat_tests.rs` | library unit |
| A5 | `a_finished_fields_request_replays_and_another_value_is_a_mismatch` | `tests/mutation_replay/bindings.rs` | non-SSH integration |
| A6 | the existing migration tests of Baseline Fact 14, which read `ITEM_READ_COLUMNS` | `src/repository/discovery.rs` | unchanged |
| A6 | `an_index_from_before_relationships_gains_them_is_marked_and_reads_as_stale`, extended (E-12) | `tests/read_items.rs` | E-12 |
| A7 | `field_filters_match_any_of_within_and_all_across` | `src/repository/read/items_tests.rs` | library unit, table |
| A7 | `repeated_field_flags_and_their_usage_errors` (also `--no-assignee`, `--no-queue` selecting a ticket whose queue is invalid, and each refused `--priority` form: `1x`, `+1`, `0x1`, `1.0`, `-1`, `2147483648`, `00000000001`) | `tests/cli/relationships.rs` | CLI, table over the four verbs |
| A8 | `ticket_priority_order_puts_priorities_first_then_ids` | `src/repository/read/items_tests.rs` | library unit, table |
| A8 | `ready_blocked_and_plan_batches_go_by_priority_then_id` | `tests/read_relationships.rs` | non-SSH integration |
| A8 | `ticket_list_order_priority_and_changed` (also `--ready` without `--order`) | `tests/cli/content.rs` | CLI |
| A9 | `ticket_show_prints_the_fields_after_team` (and none for a document) | `src/bin/manyhands-cli/human_tests.rs` | unit |
| A9 | the catalog test and help goldens (E-11) | existing | — |
| A9 | the regenerated goldens (E-7) | existing contract tests | — |

## Named Edits To Pre-Existing Tests

- E-1: `src/results_tests.rs`: `problem_codes_have_unique_snake_case_strings_and_fixed_guidance`'s list and `STORED_PROBLEM_CODES` gain the four codes after `invalid_slug`. Extension; nothing removed.
- E-2: `src/canonical/metadata_tests.rs`: `owned_keys_are_the_ones_the_parser_takes_out` and `a_patch_is_refused_at_its_first_bad_entry` gain a row per new key for a ticket, and `owned_keys_are_the_ones_the_parser_takes_out` rows that none of the five is owned for a document or a comment. Extension.
- E-3: `tests/cli/content.rs`: `lists_filter_by_metadata_and_refuse_keys_they_never_hold` gains the five keys among the `usage_error` rows. Extension.
- E-4: `src/bin/manyhands-cli/human_tests.rs`: `content_show_escapes_metadata_but_preserves_requested_body_bytes` looks for the `Metadata:` lines right after `Assignee:` in place of `Team:` when its item is a ticket (Task 0 reads which kind it uses; a document's lines stay right after `Team:`). The assertion's intent (the lines' place and escaping) is kept.
- E-5: `tests/read_relationships.rs`: `relationship_reads_are_in_the_ticket_list_ordering_unless_they_define_their_own` expects ready and blocked in ID order, oldest first, in place of newest first (decision 1, RFC decision 21); its children, plan and critical-path expectations do not change.
- E-6: `tests/read_items.rs`: `lists_carry_closed_by_and_unknown_metadata_and_open_no_item_file` expects `unknown_metadata` `{"labels": ["one", "two"]}` and the item's `priority` 2 (R-17).
- E-7: the goldens under `tests/fixtures/cli_v1/` and `tests/fixtures/read_v1/` that hold an item, regenerated with `MANYHANDS_UPDATE_GOLDEN=1` and checked by diff: every item gains the five keys; TICKET_A's `priority` 2 moves from `unknown_metadata` to `priority` (R-17); the ready, blocked and plan goldens (`ticket_ready.json`, `ticket_blocked.json`, `ticket_plan.json` and their `cli_ticket_*` twins) take the new order in Task 7 where they list more than one ticket, from the oldest-first ID order (decision 1, RFC decision 21) and TICKET_A's priority; no golden reorders in Task 2b. A `read_v1` golden is regenerated through its `tests/read_contract.rs` test first, then checked by the `tests/cli/relationships.rs` test that also compares it (Baseline Fact 30). Any other difference stops the task.
- E-8: every `TicketFilter` literal that sets `status`, `ticket_type` or `project` changes `Some(x)` to `vec![x]`; Task 0's grep lists the sites (at `9abc4f72`: `tests/read_items.rs` `ticket_filters_match_exactly_and_closure_follows_lifecycle_metadata` and `nonconforming_files_are_listed_with_null_ids_and_survive_every_filter`; `tests/cli/content.rs` `every_ticket_filter_matches_the_same_f1_filter`; `tests/cli/relationships.rs` `readiness_and_plan_filters_match_f1_and_human_only_shows_selected_tickets`; `tests/read_contract.rs` sites in `ticket_relationship_problems_match_their_schema_and_golden` and `a_nonconforming_ticket_list_entry_matches_its_schema_and_golden`; `tests/read_boundary.rs` `every_item_read`, a helper, whose calling tests run (Task 0 names them); `tests/read_relationships.rs` `filters_choose_which_tickets_are_returned_and_never_which_are_ready`; `src/repository/read/items_tests.rs` `ticket_filters_compare_whole_values_and_closure_reads_only_closed_at`; `src/bin/manyhands-cli/dispatch_tests.rs` `ticket_filter_helper_accepts_the_narrower_future_relationship_options`). Mechanical; no assertion changes.
- E-9: compile-only additions to literals in tests and test support of `ItemDto` (`fields: TicketFieldsDto::default()`), `StoredItem`, `ObservedItem`, `TicketCreateInput`, `TicketSaveInput` and `TicketWriteOptions` (the new field at its default). No assertion changes. Task 0 lists the sites.
- E-10: `src/repository/mutation/digest_compat_tests.rs`: `requests_without_metadata_digest_as_before`'s inputs gain `fields: Default::default()`; its hex digests do not change, which is the proof of A5.
- E-11: `src/bin/manyhands-cli/catalog_tests.rs` `catalog_publishes_only_the_available_verbs_options_and_requirements` gains the new options of the four verbs and `--order` of `ticket list`; the help goldens `help_root.json`, `help_resource_ticket.json` and `help_ticket_list.json` are regenerated, and their diff holds only the new options and the changed summaries of `--status`, `--type` and `--project`.
- E-12: `tests/read_items.rs` `an_index_from_before_relationships_gains_them_is_marked_and_reads_as_stale`, in that test only (not in the shared fixture or `remove_relationship_schema`): before its first refresh it writes field values into TICKET_B's file (the fixture reads the working tree, so nothing is committed), and it drops the five columns itself; it asserts the fields null and the index `stale` before the refresh, and TICKET_B's values after. Its counts do not change. Extension.
- E-13: `tests/read_items.rs` `a_stored_relationship_row_that_discovery_could_not_have_written_fails_the_read` gains a row per R-21 stored value, each read through list and `show` and expecting `internal_error`, as its `slug` rows do; the non-null `detail` row uses a well-formed item ID, since the read already refuses one that is not. Extension.

Task 0 also confirms, in `src/` (the desktop included) and `tests/`, that no other test asserts the order of more than one ready or blocked ticket; a further one is logged as E-14 onwards with its reason.

## Document Amendments

- D-1: [canonical content schema](../RFC/canonical-content-and-comment-schema.md): the owned-key list (vh-4wqvr's amendment, near line 145) gains the five; an amendment under "Tickets" (near lines 163-202) gives the five keys, their forms, the four problems, and that they never decide conformity.
- D-2: [index RFC](../RFC/repository-index-persistence-and-refresh.md): an amendment to the item-discovery row and to the relationship records paragraph (near lines 53 and 307-312): the five values and the four problems per ticket, and that ticket reads filter and order by them (PRD "RFC Dependencies": indexing and filtering the fields).
- D-3: [CLI contract](../RFC/cli-contract.md): the `ticket create` and `ticket save` rows (near lines 178-179); list ordering and filters (near lines 333-346): the new flags, "any of", the usage errors, `--order`, and that `--metadata` is no longer the one repeatable option; the human `show` amendment (near line 968): the new lines and the `Metadata:` lines after them; the input-schema note.
- D-4: [ticket relationships RFC](../RFC/ticket-relationships-and-short-codes.md): an amendment to the ordering paragraph (near lines 232-235): ready and blocked, and each batch of the plan, by priority then ID; the new filters.
- D-5: the `manyhands-tickets` and `manyhands-finding-work` skills in `skills/` and `.agents/skills/` (the same edits applied to each tree, which already differ): the fields, the inputs with a `json schema=` example each for create and save, the flags, the order, and the five keys among the owned keys; finding-work's "there is no priority field" goes, and its `problems` row no longer says only "nonconforming-file findings". Each new behaviour is marked "on a build with ticket fields (Wave 07 Cycle 01)", with what an older build answers (`usage_error` for a new flag, `invalid_input` for a new input, the newest-first ready order, a repeated flag's last value), as vh-4wqvr's R-18 does, and that after an older build has written to the same data directory, `index rebuild` restores the fields (decision 10, K-8). To match, `manyhands-polling-and-index`'s step 5, which allows `index rebuild` only for `index_unavailable` or a damaged database, gains that case (lists without the fields that `ticket show` gives, while `show` reports the index behind), and finding-work's sentence that `index refresh` brings the index up to date notes the exception; both in both trees. `manyhands-recovery`'s rule against `index rebuild` for an unregistered repository is about another case and stays. `skills/manyhands-overview/references/errors-and-exit-codes.md`, in both trees, lists the five among the keys `--metadata` refuses and the new usage errors. The minimum CLI version is not raised (vh-4wqvr R-18).
- D-6: the Wave 07 document's Cycle 01 boxes, ticked through `manyhands-documents` after the close with the owner's go-ahead, as Wave 06 Cycle 06 did; the Wave document is a managed document that Cycle 03 also edits.

Each amendment is dated and headed "Amended 2026-12-… by Wave 07 Cycle 01 (ticket fields)", as vh-4wqvr's are. The RFCs are managed documents; they are edited on the ticket branch, as Cycle amendments always have been, and reach main with the ticket's close.

## Rulings

- R-1: **`FIELD_KEYS` is a list of its own.** `RELATIONSHIP_KEYS` and its pinning test stay; both lists are taken out of `unknown_metadata`. Cost if wrong: a reader that wants "every mapping key Manyhands owns" chains two lists.
- R-2: **The reader is `ticket_fields` in `src/canonical/fields.rs`**, with one problem per key at most and `null` as absent, as the relationship reader. Cost if wrong: a later field that wants several problems per key needs a list per key.
- R-3: **`priority` is a `u32` up to `i32::MAX`,** read by `as_u64`. A quoted number, a float, a boolean and a negative number are invalid; `+1`, `0x1` and `0o1` are the integer YAML makes them (K-2). Cost if wrong: a project that writes `"1"` by habit sees a problem until it drops the quotes.
- R-4: **An identity is `CommentAuthor`'s form with exactly one `@` and no `git2::Signature` round trip.** The canonical layer does not call Git, and the RFC asks for one `@`. Cost if wrong: an identity Git would trim (a name ending in `.`) is accepted here and refused as a comment author; an address with two `@` is refused here.
- R-5: **`worker_since` is `closed_at`'s twin:** parsed by `parse_time`'s rules, stored as `closed_at` is, and printed by the formatter `closed_at` uses. Cost if wrong: sub-second precision in a hand-written value is lost in lists exactly as it is for `closed_at`.
- R-6: **The four problems are `ProblemCode`s after `invalid_slug`,** stored with hyphenated names and no detail. Cost if wrong: a reordering shows only in the pinned list (E-1).
- R-7: **`TicketFieldsWrite` reuses `RelationshipWrite`, and the binding keeps it outside `options`.** It follows the `metadata` patch, which re-entry would otherwise lose. A `Clear` on create is refused. Cost if wrong: a rename of `RelationshipWrite` later touches more call sites.
- R-8: **The digest gains each of the three only when the request carries it, after `metadata`.** Requests recorded by 0.2.2 and before this Cycle replay. Cost if wrong: every recorded ticket request answers `request_mismatch` on retry.
- R-9: **The CLI checks the forms itself and names the field in human stderr;** the JSON answer is `invalid_input`, as for every input error. `null` on create is a type error, as for `project`. Cost if wrong: a caller learns which field was wrong only from the human output, as today for `metadata`.
- R-10: **Five plain columns through `ITEM_READ_COLUMNS`,** invalid values stored as null, problems in `item_problems`. Cost if wrong: none beyond a refresh on upgrade.
- R-11: **`TicketFilter`'s field conditions become lists; `queue` and `assignee` take a `PresenceFilter`; repeatability is a catalog marker.** The conflicting flags then cannot be expressed in the library. Cost if wrong: Cycle 04 wraps the type rather than reusing it; the field-type change touches the literals of E-8.
- R-12: Superseded by decision 8 (`--queue ""` matches nothing; an empty list is no condition).
- R-13: **Priority order is applied at the read layer.** `TicketGraph` is untouched, so batches, numbers and the critical path are unchanged; ready and blocked use `list_by_priority`, children and find keep the list order. Cost if wrong: none for this contract; a later planning order needs the graph to know priorities.
- R-14: **`--order` is on `ticket list` only, through `list_tickets_ordered`;** `list_tickets` keeps its signature for the desktop. Cost if wrong: one more library entry point.
- R-15: **`ItemDto` takes the five through a flattened `TicketFieldsDto`,** so each of about 60 literals names one field; the JSON keys sit at the item's top level. Cost if wrong: a consumer of the Rust type reads `item.fields.queue` rather than `item.queue`.
- R-16: **Human `ticket show` prints the three fields always and the worker record when present, between `Team:` and `Metadata:`;** `document show` prints none (decision 9). Cost if wrong: one test edit (E-4) and a contract sentence.
- R-17: **The fixture's `priority: 2` becomes the field** (vh-4wqvr's execution ledger, Task 10), so the goldens show a ticket with a priority. Cost if wrong: none; the free-form case keeps `labels`.
- R-18: **Both skill trees are edited, and the minimum version is not raised.** Cost if wrong: none.
- R-19: **The desktop changes at compile level only** (Part C item 8, E-9). Cost if wrong: none; Cycle 02 owns its behaviour.
- R-20: **An item's problems list its stored relationship problems, then its field problems, then the computed relationship problems, in a list and in `show` alike** (Part D item 7). Cost if wrong: `show` reports the index as behind for every ticket with a field problem and a computed one, which is why both paths build the list before `relate()`.
- R-21: **Stored field values are checked on read, as slugs are** (Part D item 9). Cost if wrong: a tampered index row shows a value no file could give.
- R-22: **The SSH targets are chosen by path** (Cycle document, Exclusions): `mutation_remote`, `comment_publication` and `cli_remote`, plus whatever Task 0's mapping adds. A new field at its default in a struct literal of a shared support file (`tests/support/`, not `ssh_*`; at `9abc4f72`, `tests/support/mutation.rs:371`, `:389`) selects no target: it changes no behaviour, and the static gates compile every target, SSH ones included. Any other edit to a shared support file is mapped as AGENTS.md says, and run when unsure. Cost if wrong: a slow target run once more than needed, or one not run that only compiles differently.
- R-23: **The ticket branch is published with `item sync`, and the managed documents are finished through `manyhands-documents` after the close,** as Wave 06 Cycle 06 did. Cost if wrong: none.
- R-24: **Every build, check and test command in the ticket worktree uses `--all-features`,** as the gates do, so one crate graph is built; the compile check between steps is `cargo check --locked --all-features --all-targets`. `cargo fmt` and the CLI run from the main checkout are as they are. Cost if wrong: a slower first build.

## Known Limits

The Cycle document's K-1 to K-8.

## Unverified

- The exact literal sites of E-8 and E-9: Task 0 greps them and records the list in the ledger.
- `#[serde(flatten)]`: the source review read `ItemDto` (no `Deserialize`, no custom serializer), the golden renderer (sorted keys) and the schema checker, and found it safe; it has not been run. The item schema test (A9) fails if it is not.
- That no desktop test reads `priority` through `unknown_metadata`: `src/desktop/model/conflict/names_tests.rs:21` names `priority` as a file key, which this Cycle does not change; Task 0 confirms by grep.

## Alternatives Rejected

- **The five as struct fields of `Ticket`:** a wrong type would make the file nonconforming (`optional_item_string`), against RFC decision 1.
- **A fifth problem code for `worker_since`:** decision 2.
- **Plain fields on `ItemDto`:** five lines at each of about 60 literals (R-15).
- **Priority order inside `TicketGraph`:** it would move the critical path's tie-breaks and the batches' ID order for no contract gain (R-13).
- **`--order` on ready, blocked and plan:** their order is the contract's (decision 21); the RFC asks for it on `ticket list` only.

## Risks

- **A golden diff hides an unintended change.** E-7 regenerates many files; the task reads each diff and stops on anything but the three expected kinds.
- **Cycle 03 edits the same files in parallel** (`src/results.rs`, the registry migration, the CLI contract, the skills). Whichever lands second merges main; Task 0 and the final task check `git merge-tree`.
- **The order of `ticket ready` changes for every user** (RFC decision 21). The skills and the CLI contract say so.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | `index status` does not list item problems | settled | A2 reads problems from list and show only | Baseline Fact 17 |
| Planning | `Absent` changes a digest | settled | The fields are left out of the digest when not carried (R-8) | Baseline Fact 11 |
| Planning | `ItemDto` has about 60 literals and no `Default` | ruling | A flattened `TicketFieldsDto` (R-15) | Baseline Fact 20 |
| Planning | `Tickets::list` also serves children and find | ruling | `list_by_priority` for readiness only (R-13) | Baseline Fact 22 |
| Review round 1, source and feasibility | Revision 1 | review | 0 Blocking, 5 Important, 12 Minor | reviewer report, 2026-12-04 |
| Source S-1, contract C-1 (Blocking) | A6 named a helper, not a test | settled | The real migration tests; E-12 | Baseline Fact 14 |
| Source S-2 | A longer `RELATIONSHIP_PROBLEMS` breaks a pinned assertion | settled | `FIELD_PROBLEMS` beside it, with a twin test | Baseline Fact 16 |
| Source S-3, contract C-2 | The catalog test and help goldens change | settled | E-11 | Baseline Fact 28 |
| Source S-4, contract C-6 | SSH targets by path | settled | R-22 | AGENTS.md table; Baseline Fact 27 |
| Source S-5 | Problems in different orders on list and `show` would read as stale | settled | R-20 revised, Part D item 7, an A2 row | Baseline Fact 16 |
| Source S-6 to S-17 | Literal sites, `--priority` forms, K-2, the schema's `1.0`, a replay limit, the binding's own refusals, a row that could not fail, golden order, the skill trees, the desktop's problems, stored-value checks, exports and paths | settled | Applied: Part C item 8, decision 7, K-2, K-5 to K-7, A4 rows, A7 row moved to the CLI, E-7, D-5, K-1, R-21, Task 0 | reviewer report |
| Review round 1, contract and consistency | Revision 1 | review | 1 Blocking, 11 Important, 15 Minor; questions answered as decisions 6 to 9 | reviewer report, 2026-12-04 |
| Contract C-3 | The ready and plan goldens can reorder | settled | E-7 | Baseline Fact 25 |
| Contract C-4 | The save re-entry test could not fail | settled | A create retry | Baseline Fact 32 |
| Contract C-5, C-21, C-22, C-23, C-24 | The managed documents at closure, notes, statuses, ssh-agent, native CI, publishing | settled | Plan Task 9 as Wave 06 Cycle 06's Task 15; R-23 | Wave 06 Cycle 06 plan, Task 15 |
| Contract C-7 | The skills' build markers and the errors reference | settled | D-5 | vh-4wqvr R-18 |
| Contract C-8, C-10, C-13, C-14 | List order with `--ready`, empty lists, `--queue ""`, `document show`, `--priority` text | decision | Decisions 6 to 9 | Owner, 2026-12-04 |
| Contract C-9 | "Absent" hides a bad raw key from a guard | settled | Cycle 05 obligation in the Cycle document | RFC guard rules |
| Contract C-11 | Stale observation and same-value saves | settled | A4 rows; the existing save rules | Cycle document Contract 3 |
| Contract C-12 | Task 2 too large | settled | Split into 2a and 2b | plan |
| Contract C-15 to C-20, C-25 to C-27 | Wording, citations, D-2, test layers, acceptance coverage, precision, desktop grep, Cycle 06's order, interfaces | settled | Applied | reviewer report |
| Review round 2, scoped re-review | Revision 2 (`cbd8f222`) with the Cycle document's revision 3 and the plan's revision 2 | review | 1 Blocking, 2 Important, 14 Minor | reviewer report, 2026-12-04 |
| Re-review R2-1 (Blocking) | E-13 aimed at a snapshot test that reads none of the stored fields | settled | E-13 retargeted to the list-and-show tamper test | Baseline Fact 34 |
| Re-review R2-2 | E-12 could not fail: the fixture's tickets have no fields | settled | E-12 writes TICKET_B's fields in that test only | Baseline Fact 34 |
| Re-review R2-3 | An older build writing to a migrated index | decision | Known limit with a rebuild note (decision 10) | Baseline Fact 33 |
| Review round 3, scoped re-review | Revision 3 (`857b11ff`) with the Cycle document's revision 4 and the plan's revision 3 | review | 0 Blocking, 1 Important, 9 Minor; all applied in revision 4, not independently reviewed | reviewer report, 2026-12-04 |
| Re-review R3-1 | The rebuild note against the polling-and-index skill's rule | settled | D-5 amends that rule and finding-work's refresh sentence | `skills/manyhands-polling-and-index/SKILL.md:25`; `skills/manyhands-finding-work/SKILL.md:123` |
| Re-review R3-2 to R3-10 | E-13's detail row, E-12's commit, the File Map, K-5 and Fact 29's bounds, "only desktop production edits", R-24's scope, R-21's time check, R-22's scope, E-7's citation | settled | Applied | reviewer report |
| Re-review R2-4 to R2-17 | `equal_values`, the create retry's name, the desktop's production literal and the grep, R-21's gaps, "committed", the closing `ticket.md` commit, the compile check's features, golden attribution, `help_root_text.txt`, Known Limits, K-5, `every_item_read`, shared support files, a stale row | settled | Applied | reviewer report |
