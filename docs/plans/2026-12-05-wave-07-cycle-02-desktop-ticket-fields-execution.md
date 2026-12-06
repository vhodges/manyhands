# Execution ledger: Wave 07 Cycle 02, desktop ticket fields (vh-s86v0)

Ticket `01M91AKXWABH7V40A19JQ0ZV8E` (vh-s86v0), branch `manyhands/ticket/01M91AKXWABH7V40A19JQ0ZV8E`. Plan: managed document `01M94604BQ1RD3TZBA1HVTZFFN`, `docs/plans/2026-12-05-wave-07-cycle-02-desktop-ticket-fields-implementation.md`, approved 2026-12-05 at revision 5 (`2d10205f`; revision 6 `0063a094` the status only). Design: managed document `01M94603H1QT04Y4W3KBEKBPCZ`, approved at revision 5 (`e4e18c48`; revision 6 `68108048` the status only). Cycle document: managed document `01M94602PC8W2RY0SFA7R86HK8`, approved at revision 6 (`1c284e92`; revision 7 `60e24649` records the approval, decision 7).

Execution: subagent-driven; implementers are the `cycle-implementer` agent (Sonnet 5.5, high effort); task reviewers chosen by risk; the final whole-branch review on the most capable model. Only the orchestrator writes this ledger, saves the ticket's status, comments and publishes. Cycle 04 (vh-r0fxr) is planned in another session; this Cycle starts first, and the orchestrator tells that session before each cargo command (one at a time on this machine).

## Baseline

- 2026-12-05. Fetched; `origin/main` = `bf58dbc1cacb9d1fe4e2786c175cef0b03104b66`, merged into the branch during planning at `74912606` (a merge, not a rebase). Ticket HEAD at Task 0: `a188eb25` (the approval comment); `merge-base --is-ancestor origin/main HEAD` passed, so no merge was needed. Never rebased. `origin/main:AGENTS.md` is unchanged since planning.
- Cycle 04 (vh-r0fxr) has not landed (its documents are in review); vh-j39te has no draft-file change. Task 6b is not brought forward.
- The ticket's status was saved `in_progress` and published (`7dce9126`).
- Notes left at approval: vh-r0fxr comment `01M94BTJ8N9Z6FS7QN3EZABYKQ`, vh-j39te comment `01M94BTK42XT6N279F6PDHN5VQ`; the approval comment on this ticket `01M94BTKZ2T3YSDXA01P05J4KZ`.
- References (plan Task 0 Step 2), checked by a read-only agent against `7dce9126` (src, tests and examples unchanged since `74912606`): design Baseline Facts 1 to 21 and Parts A to I all hold. Three lines moved, each found by its quoted text: `the_comparison_has_a_row_per_field_with_three_values` starts at `view/draft_comparison_tests.rs:120`; `shown_new_item` is `model/drafts/create.rs:103-176`; `Intent::TicketCreate` is `services/requests.rs:311-322`.
- Production sites the plan's E-1 grep does not show (they are production edits within their tasks, not test edits): `services/requests/build.rs:215` and `:283` (the `Intent::TicketSave` and `TicketCreate` arms, Task 3); `model/tickets.rs:89` (`TicketQuery`'s `Default`, Task 6); `src/drafts/schema.rs:357` (the `FileFields::Ticket` pattern in `From<FileFields>`, Task 1). `view/draft_comparison.rs:108` (`field_value`) and `src/drafts/compare.rs:138` (`value`) end in a catch-all arm, so a missing arm for a new field compiles and shows "none" or drops the field: only E-8 and E-10 catch it, and Task 1 runs both.
- E-1 sites (Step 3): 32 `DraftFields::Ticket`, 9 `Intent::TicketSave`, 5 `Intent::TicketCreate` and 1 `TicketQuery` test literals or patterns without `..` (list in the SDD workspace, `task-0-references.md`). `TicketRow` literals exist only in `model/tickets.rs`. Correction to design E-1: of the two schema test builders only `ticket_fields` (`src/drafts/schema_tests.rs:22`) is a literal; `ticket_draft` uses it.
- Sweep (Step 3): no existing test beyond E-1 to E-13 pins what this Cycle changes (version and newer fixture, comparison rows, export keys, the sheet's rows and Tab walks, `ChipField::FIELDS`, conflict names, the filter bar). `model/drafts/rows_tests.rs:215` builds `NewerFormat { version: 2 }` with no file and needs no edit. The sheet's Tab walks use `TAB_LIMIT` 40.
- Test paths (Step 4): every module path and test name the plan names is right: `drafts::<module>_tests::<name>` for `--lib`, `format::` and `access::` for `--test drafts`, and the desktop paths of the Global Constraints. Notes for implementers: `act` comes from `crate::desktop::view::dock::tests::support::act`; `ticket_view_tests`' `item()` builder is private to its module, so `model/edit/fields_tests.rs` builds `ItemDto` literals; the `create_intent` and `shown_new_item` tests in `model/drafts_tests.rs` are the first there. `tests/drafts/format.rs:94` `a_file_with_a_time_out_of_range_is_listed_damaged_and_kept` imports `crate::support::{drafts, list, store}`; the version 1 store test uses `store`, `drafts(data)`, `list`, `claim`, `store.raw_bytes` and `claim.write(…)`.

## Pre-flight scan

| Tasks | Shared file or interface | Found |
| --- | --- | --- |
| 1 → 2, 3, 4b | `DraftFields::Ticket`'s `queue`, `priority`, `assignee`; `drafts::priority_of` | Task 2's `invalid_message` and Task 3's `fields_write` use `priority_of`; Task 4b's restore test reads the three. Same names and types in every Interfaces block. Consistent. |
| 1 ↔ 3 | Task 1's review test and Task 3's `fields_write` | The review test asserts the result's field equals the new base's (design Testing row A (review)), which is what `fields_write` turns into `Unchanged`; it needs no `fields_write`. Consistent. |
| 1, 3, 6 | E-1 | `DraftFields::Ticket` literals in Task 1, `Intent::TicketSave`/`TicketCreate` in Task 3, `TicketQuery` in Task 6, each in the task that changes the type. Consistent. |
| 2 → 4a, 4b, 6 | `Field::{Queue, Priority, Assignee}`, `ids`' arms, `TicketRow.queue` | `Field::TICKET` gains the three in Task 2, so `sync_controls` makes their controls before Task 4a draws them; nothing reads an undrawn control. `TicketRow.queue` has a production reader in `of_open_rows`. Consistent. |
| 2 ↔ 4a | `id_short_code_closure_and_every_other_key_are_not_editable` (E-11) | Its Tab walk from Team reaches no new control until Task 4a draws them; E-11 is applied in Task 4a. Consistent. |
| 3 → 4a | `Intent` `fields`, `fields_write` | Task 4a's view tests save through them. Consistent. |
| 4a → 4b, 5 | `ChipField::{Queue, Priority, Assignee, Worker}` | Added in Task 4a with production readers (`ticket_rows`' focus, `field_of`); `chips()` draws them in Task 5. Consistent. |
| 4b → 6 | `TicketRow.assignee`, `.closed_by` | Read by `add_identities` in Task 4b; `assignee` also by Task 6's filter. Consistent. |
| 5 | `model/conflict/names.rs` (E-12) | Shares no file with another task. Consistent. |
| 6 → 6b | none | Task 6b runs only if Cycle 04 is found merged (R-12). |
| 7 → 8 | the documents | Consistent. |
| 1 (own text) | the version 1 migration from the base's source, and its test's source front matter (the base path's ID, `manyhands_managed`, `manyhands_kind`) | Matches design Part A item 5. Consistent. |
| 4b (own text) | `queue_and_assignee_suggestions_come_from_loaded_tickets` names a comment author that is not offered | Matches decision 6 and R-6. Consistent. |

## Rulings made in execution

- X-1 (Task 1): `#[allow(clippy::large_enum_variant)]`, with a comment, on `DraftFields` and `FileFields`, which the three fields made large. The repository allows this lint the same way elsewhere (`src/drafts/store.rs:85`, `:100`; `model/drafts/rows.rs:46`; `closure/mod.rs:366`); boxing would change a public type with about 120 literals. Cost if wrong: one larger enum.

## Test edits applied

- Task 1: E-1 (the `DraftFields::Ticket` sites of Task 0's list, `src/repository/context_retirement/acceptance_tests.rs` included; compile only), E-2 to E-8 and E-10, as the design words them.

## Task log

- Task 0: complete. Ledger started; references, E-1 sites, sweep and test paths checked; ticket `in_progress`.
- Task 1: complete (commits `30932d4..92d1b49`, review clean). The draft's three fields, `drafts::priority_of`, draft file version 2 with the version 1 migration from the base's source, the comparison's eleven fields, export, the review and the draft comparison. Tests, each red first (a compile red for the drafts target; a runtime red of the migration test with the migration stubbed off; stub reds for 8 of 9 library tests and the desktop tests), then green: `--test drafts` `format::{golden_files_decode_and_encode_to_the_same_bytes, a_newer_version_is_reported_with_its_number, version_1_files_are_read_and_written_as_version_2, a_version_1_ticket_draft_takes_its_fields_from_its_base_source, a_version_1_file_is_kept_until_its_holder_writes_it}`, `access::damaged_and_newer_files_survive_the_store_byte_for_byte`; nine `--lib drafts::…_tests` tests; seven desktop tests (review, draft comparison, drafts page, restore), two of them added beyond the brief (`base_as_read_normalizes_queue_priority_and_assignee_as_it_does_project`, `the_comparison_shows_the_text_of_queue_priority_and_assignee`). Static gates clean. Task review (Opus): approved, 0 Critical, 0 Important, 3 Minor. Deferred: M1 the `..` that `save_intent` and `create_intent` now end in, to Task 3, which binds the three; M2 a ten-digit priority above `u32::MAX` in `a_priority_is_written_one_way` (handled, untested); M3 `model/drafts/rows_tests.rs:215` still uses version 2 as its newer number (no file; optional renumbering). M2 and M3 go to the final review.

## Gate runs
