---
id: 01M90FST78CE4J2MCZDAH36FC2
title: 'Design: Project-Defined Front-Matter Fields'
manyhands_managed: true
manyhands_kind: document
---
# Design: Project-Defined Front-Matter Fields

Ticket: vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`). Status: **implemented**, 2026-12-04 (vh-4wqvr's review approved by the owner). Approved by the owner, 2026-12-04, after review rounds 1 and 2 (round 2's edits not independently reviewed). Amended 2026-12-04 during implementation by the plan's approved planning amendments P-1–P-3 (B rule 4a; E) and by an execution ruling on the comment retry rows of "Required outcomes" (execution ledger, Task 5), and at the owner's note that `priority` is becoming a standard ticket field, after which the Intent no longer names it (or an estimate) as a project key. Base: main `54e47e5c` (0.2.2). Size: a medium change across the library, the CLI, three RFCs and six skill files; no desktop behaviour changes.

## Intent

Projects keep their own front matter on items: this repository's tickets carry `wave` and `cycle`, its documents carry `date`, `author`, `status` and `tags`, and other projects want a component, a customer or a review area. Manyhands already keeps such keys through every save, and reads already report them as `unknown_metadata`, but nothing can write them: `ticket create`, `ticket save`, `document create`, `document save` and `comment add` accept only the keys Manyhands defines. Today the only way in is to edit the file by hand outside Manyhands and save over it. This change lets those five writes set, change and remove a project's own keys, lets lists filter by them, and prints them in human `show` output.

## Decisions (owner, 2026-12-04, in the planning chat; 1–7 recorded in ticket comment `01M90EKTH7NW4XFM4JBK88VBHD`; 8–12 in ticket comment `01M90J4HQGRSC0ACGQYQ4RFHFX`)

1. **Free-form keys now.** Any key Manyhands does not own may be written, within decision 11. Declaring a repository's fields in `.manyhands/config.toml` is vh-wahys (`01M90DJNSAKDKAE9PQZT1Q04NX`), which builds on this ticket; the two are not mutually exclusive.
2. **Values are JSON values**, as reads report them: string, number, boolean, list or map, written as the matching YAML. Null removes a key.
3. **The input is an optional `metadata` object**, merged key by key: a key sent is set, null removes it, a key left out stays as it is. Create and add refuse null.
4. **Refused keys:** the keys Manyhands owns for that kind of item, and any key starting with `manyhands_`.
5. **Also in scope:** human `ticket show` and `document show` print the fields; `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` and `document list` filter by them; `comment add` takes `metadata`.
6. **The filter** is `--metadata key=value`, or `--metadata key` for presence, repeatable, every one must match, by text: a string matches equal text, a number or boolean its JSON spelling, a list any of its elements.
7. **vh-j39te** (`01M5X0YK5JQSMEZH59K38X8458`) keeps the desktop details sheet and the drafts store, drops the library and CLI parts (moved here) and depends on this ticket.
8. **Comments stay in scope** after the owner was told they bring in the comment retry path and the `comment_publication` SSH target.
9. **Design documents:** this design and an implementation plan, as managed documents, with no Cycle document, as vh-f3wts did.
10. **The comment checkpoint proof drops its empty-unknown check** (review round 1, source finding 1). The proof keeps pinning the checkpoint commit by its exact message, its parent and its one added file, and treats extra keys as it treats the body: `checkpoint_comment` compares neither, and the receipt proof compares both with the request when it has one (R-20; this sentence was corrected in review round 2, which found that the receipt proof compares the body).
11. **Key rules beyond the owned keys:** a key that is empty, holds a control character or holds `=` is refused (review round 1, contract finding 1). Every key Manyhands writes can then be named by the filter.
12. **A refused key is named in human output only;** the JSON answer is `invalid_input` with no detail, as for every input error today. Stated to the owner as the default on 2026-12-04; no objection.
13. **The design is approved** (owner, 2026-12-04, in chat: "Looks good, approved.").

## Goals

- The five writes take `metadata`, in the library and the CLI, with the same rules in both.
- Every key the write does not name keeps its value and its place in the file, as today.
- A write that changes nothing is `already_applied`, and a retry of the same request replays, as today.
- A request recorded by 0.2.2 still replays after the upgrade.
- A comment with metadata is published, retried and resumed like any other.
- Lists filter by metadata; human `show` prints it.
- The RFCs and skills describe the new input, filter and output.

## Non-goals

- No declared fields, types, vocabularies or defaults (vh-wahys).
- No desktop editing and no draft-file change (vh-j39te). The desktop compiles and sends no metadata.
- No `metadata` on `document move`, `document repair`, `ticket repair` or `ticket slug-assign`. A repair already writes the whole file.
- No metadata write on a lifecycle-closed ticket: `ticket save` and `comment add` keep answering `ticket_closed` for it.
- No change to how unknown keys are read, ordered or stored in the index, and no change to the JSON read output.
- No change to comments' human output (`comment list` prints no bodies and gets no metadata lines).

## Facts checked

Read on main `54e47e5c`. Line numbers are approximate where marked `~`.

1. The canonical RFC requires preservation: "A conforming implementation MUST preserve unknown front-matter keys and user-authored Markdown body content during a read-modify-write operation" (`docs/RFC/canonical-content-and-comment-schema.md:39-41`) and "values not listed here are permitted and MUST be preserved" (`:141-143`). No RFC reserves a key prefix.
2. `canonical::parse_item` (`src/canonical.rs:505`) takes each key it defines out of the front-matter mapping and leaves the rest in the item's `unknown: Mapping` (`Document` `:157`, `Ticket` `:173`, `Comment` `:463`). A ticket's `slug`, `parent` and `deps` stay in `unknown` (`RELATIONSHIP_KEYS`, `:192`). A comment's `created_by` is taken only when it is a non-empty string with no NUL (`comment_author`, `:1194`). Only `manyhands_managed` and `manyhands_kind` of the `manyhands_` keys are taken out: any other `manyhands_*` key in a hand-written file stays in `unknown`.
3. `canonical::serialize_item` (`:977`) clones `unknown`, then inserts the known keys, ending with `manyhands_managed` and `manyhands_kind`, so the file holds the unknown keys first, in their order, then the known keys. `remove_known` uses `shift_remove`, so the keys after a removed one keep their order (`:1307-1311`). `insert_known` overwrites a same-named key in place (`:1313`).
4. A ticket edit sets the six draft fields on the parsed file and then applies `TicketWriteOptions` to `unknown` with `apply_ticket_write_options` (`src/repository.rs:245`, `~:3416-3443`): a replaced key keeps its place and a new one follows the others. A ticket create starts from an empty mapping plus `slug`, `parent` and `deps` (`~:3369-3412`).
5. A document create starts from an empty `unknown` (`:2960`); a document edit sets only `title` and `body` on the parsed file (`~:3016-3017`).
6. A new comment's `unknown` is empty (`:3876`). A comment add that finds its file already there (a retry) refuses it as `OccupiedItemPath` unless the file's `unknown` is empty (`:3843-3853`, the check at `:3848`).
7. The comment publication proves a checkpoint commit with `checkpoint_comment` (`src/repository/comment_publication.rs:892-938`): the commit's message is `Checkpoint comment <id>`, its parent is the binding's `pre_checkpoint_oid`, it adds exactly one file at the comment's path with mode `100644`, and the parsed comment has the binding's `id`, `item_id` and `parent_id` and an empty `unknown` (`:932`). It does not compare the body. It is called by `prove_comment_receipt` (`:750`), which runs after every new checkpoint (`src/repository.rs:4043`), and by `find_comment_checkpoint` (`:851`), where a failing candidate makes the search ambiguous; so every retry and `operation resume` go through it. `prove_comment_receipt` takes the request's body when there is a request (`comment_publication.rs:350`, `:413`, `repository.rs:4043`) and refuses a different committed body as `OccupiedItemPath` (`:751-757`); `operation resume` passes none (`:517`). No test pins the empty-unknown clause.
8. The ticket binding's `holds` (`src/repository/mutation/bind/ticket.rs:296`) rebuilds the intended file as the domain does (the draft's fields, then the relationship options) and compares the whole `canonical::Ticket`, `unknown` included. `validate` (`:351`) serializes a probe whose `unknown` is empty. `fields` (`:803`) names every binding and draft field exhaustively for the digest, and leaves out `options` as "worked out by `prepare` or on re-entry" (`:840-842`); `prepare` sets the relationship options (`:480-481`).
9. Re-entry of an accepted request does not call `prepare` or `validate`: they run only on a first call (`src/repository/mutation/execute.rs:~285`).
10. The document binding's `holds` (`bind/document.rs:311`) requires `unknown` to be empty for a create and does not compare it for a save or a move. `validate` (`:341`) probes with an empty `unknown`. The digest is built in `fields` (`:846`).
11. The comment binding has no `holds`. Its digest (`bind/comment.rs:~796-812`) covers `comment_id`, `parent_id`, `body` (as bytes) and `created_by`.
12. `FieldValue` (`src/repository/mutation/identity.rs:128`) has no map variant. `IntentDigestBuilder::field` (`:217`) always feeds the field's name and a tag (`Absent` is tag 0), so a field added to a binding's digest changes every digest of that command, absent or not. On replay the stored digest is compared with the request's (`reply.rs:74-79`), and a mismatch answers `request_mismatch` (`replay.rs:154`). The only version is the domain string `manyhands request v1` (`identity.rs:140`).
13. `serde_yaml::Mapping` derives `PartialEq` over an `IndexMap`, so two mappings with the same entries in another order are equal (`serde_yaml-0.9.34/src/mapping.rs:13`).
14. The CLI reads input into its own `Json` tree whose objects are `BTreeMap`s (`src/bin/manyhands-cli/input.rs:~281-290`), so an object's keys arrive in byte order, and a duplicate key is refused at any depth. `InputObject::only` refuses an unknown field as `UnknownField`; its detail ("Unknown input field: …") is printed only by human failure output, and the JSON envelope carries no detail (`render.rs:128-137`). A save whose input lacks draft fields reads the item to fill them (`fill.rs:34-41`, `:81-83`).
15. The input schemas are closed. `tests/cli/input_schemas.rs` `assert_closed` (`:433`) requires `additionalProperties: false` on every object, recursively; the test validator itself treats a missing `additionalProperties` as open (`tests/support/schema.rs:226`).
16. Reads report unknown keys as `unknown_metadata` (`ItemDto`, `CommentDto`), JSON with keys sorted at every depth (`src/repository/discovery.rs:382-412`). A YAML `null`, a tagged value, a number that is not finite, a nested map with a key that is not a string, and a container nested deeper than `MAX_UNKNOWN_METADATA_DEPTH` = 64, "counting a top-level key's own value as 1", all read as `null`; all but the first are flagged `metadata_not_representable` (`:250-262`, `:320-328`). A ticket's relationship keys are taken out (`:284-290`). The output schemas declare `unknown_metadata` an open object, one of five allowed (`tests/read_contract.rs:479`).
17. `TicketFilter` (`src/repository/read/items.rs:82`) derives `Default`; `matches` compares exact text, and a nonconforming entry is never removed by a filter. `list_items` takes `Option<&TicketFilter>` and `list_documents` passes `None` (`:2476`). Each `StoredItem` holds its parsed `unknown: UnknownMetadata` (`:229`, `:1068-1082`), so a filter needs no extra read. Ready, blocked and plan filter through the same `matches` (`src/repository/read/graph.rs`, from `:1074`).
18. The CLI builds every verb's flags from `catalog::OptionSpec` (`catalog.rs:33`: name, value, required, summary) with `ArgAction::Set` (`parse.rs:72-100`), and the root sets `args_override_self(true)` (`parse.rs:41`). Clap 4.6.7's `ArgAction::Append` does not apply self-override (`clap_builder-4.6.7/src/parser/parser.rs:1226-1240`), so one flag can be made repeatable by name without a catalog or help-schema change. The help option schema is closed: `name`, `value`, `required`, `summary` (`schemas/v1/cli_help_option.schema.json`).
19. `parse::validate` (`parse.rs:~200-229`) returns a usage error for flag combinations after parsing (`--ready` with `--blocked`), and knows the command's resource.
20. Human `item_show` (`src/bin/manyhands-cli/human.rs:366`) prints no unknown metadata. `serde_json` escapes only U+0000–U+001F, `"` and `\` in strings, so compact JSON can hold U+007F and the C1 controls.
21. Conflict resolution keeps a comment's `created_by` and `author` unknown keys fixed (`src/repository/integration/validate.rs:267-275`).
22. A resume takes up a comment only once it is checkpointed; a write that stopped before that needs its original request, whose input no record holds (`src/repository/mutation/bind/resume.rs:25-40`, `:205-213`). So `metadata`, like the body, travels in the request.
23. A lifecycle-closed ticket refuses `ticket save` and `comment add` with `ticket_closed` (`docs/RFC/cli-contract.md`, taxonomy rows `:177`, `:180`); a closing ticket accepts both.
24. Struct literals that name every field, which a new field breaks, in test code (`tests/`, `*_tests.rs`, `src/desktop/test_support/`, `src/repository/setup/test_world.rs`): `TicketFilter` 2 (`tests/cli/content.rs:443`, `tests/read_items.rs:1342`); `TicketWriteOptions` 6; `TicketCreateInput` 14; `TicketSaveInput` 15; `DocumentCreateInput` 4; `DocumentSaveInput` 9; `CommentAddInput` 13; and one `CommentAddBinding` (`src/repository/mutation/bind/comment_tests.rs:117`). The drafts would be far more: `TicketDraft` 66 and `DocumentDraft` 60 in all. `submit_comment_with` is called from 9 test sites (`src/repository/command_index_tests.rs:958` and 8 in `tests/mutation_remote/comment_domain.rs`).
25. Tests that pin what this change touches: `src/bin/manyhands-cli/catalog_tests.rs:202` (`catalog_publishes_only_the_available_verbs_options_and_requirements`) lists each verb's exact options; `tests/cli/discussion.rs:107-117` asserts the `comment_add` example's exact fields; `tests/cli/skills.rs:335-370` requires the skills' `Minimum CLI version` to be no newer than `CARGO_PKG_VERSION`; `tests/cli/inventory.rs:410-425` reads every backticked word in a taxonomy row's first column as a command.
26. `serde_json`'s `preserve_order` feature is on in every build with the `desktop` feature, through GPUI's manifest, which includes the CLI binary when it is built so; it is off otherwise.
27. `.claude/skills` is a symlink to `.agents/skills`, which mirrors `skills/` with some drift; earlier Cycles changed both in the same commits (for example `4147abed`).
28. On main, 32 closed tickets carry `wave` and 25 `cycle` (39 tickets carry `wave` across all branches); 194 documents carry `date` and `author`, 174 `status`, 2 `tags`. The desktop's conflict merge keeps its own lists of the keys that are struct fields (`src/desktop/model/conflict/merge.rs:103-114`).

## Approaches

Where the library carries the patch:

1. **In the drafts** (`TicketDraft`, `DocumentDraft`). Natural for vh-j39te's sheet, but the drafts have 126 full literals (fact 24), they are fields the digest names, and they are whole values while metadata is a patch.
2. **Beside the drafts, as relationship writes are** (picked). The mutation inputs gain one field each, and each binding keeps it as a field of its own; the domain receives it through `TicketWriteOptions` (tickets), a new `DocumentWriteOptions` (documents) and a crate-internal parameter (comments). 64 test-code literals change, all by adding the empty value (E-2, E-3, E-7).
3. **New mutation variants for metadata writes.** No literal changes, but two requests for one save, and a save and a metadata change could not be one checkpoint.

## Design

### A. The keys Manyhands owns

`canonical` gets one list of the keys Manyhands owns per kind, used by the write check and the filter check:

| Kind | Owned keys |
| --- | --- |
| every kind | `id`, `manyhands_managed`, `manyhands_kind`, and any key starting with `manyhands_` |
| document | `title` |
| ticket | `title`, `type`, `status`, `project`, `team`, `closed_at`, `closed_by`, `slug`, `parent`, `deps` |
| comment | `item_id`, `parent_id`, `created_at`, `created_by`, `author` |

A table test pins the list against `parse_item`: each owned key other than the relationship keys, `author` and the `manyhands_` prefix is one the parser takes out of `unknown` for that kind.

### B. The metadata patch

A library type holds an ordered list of entries, each a key and a change: set to a JSON value (`serde_json::Value`), or remove. An empty list changes nothing.

**Check.** One public library function checks a patch for a kind and a verb. It goes through the entries in order, applies the rules below to each, and answers the first failure with its key. The binding runs it and answers `invalid_input`; the CLI runs it while it reads the input, so that human output names the key (decision 12). An entry is refused when:

1. its key is empty, holds a control character (Unicode category Cc) or holds `=` (decision 11);
2. its key is owned for the kind (table A);
3. its key was already named by an earlier entry;
4. it removes a key in a create or an add;
4a. it sets a key to a top-level JSON `null` (refusal `NullSet`; a caller that means to remove sends a remove; a `null` nested inside a list or map is a value) — planning amendment P-1, approved 2026-12-04;
5. its value nests a list or map deeper than 64, counting the value itself as 1, as the read side counts (fact 16);
6. the one-entry mapping `{key: value}`, written as YAML and parsed again, is not equal to itself (R-7).

**Conversion.** JSON null, boolean, string, list and map become the YAML value of the same kind. A number that `serde_json` holds as an integer (`is_i64` or `is_u64`) becomes a YAML integer, and any other number a YAML float, so `1.0` stays a float. A map's keys are written in key order at every depth, whatever order the caller's map keeps (R-5). Key order everywhere in this design is the byte order of the UTF-8 text (Rust `String` order).

**Apply.** Entries apply in order to the item's `unknown` mapping:

- a set whose key is absent appends the key after the existing unknown keys; since `serialize_item` writes Manyhands' own keys after the unknown ones, a new key lands before `id`;
- a set whose key holds a different value replaces the value in place;
- a set whose key already holds an equal value (YAML equality, which ignores map order, fact 13) leaves the stored value as it is (R-19);
- a remove takes the key out with `shift_remove`, so the keys after it keep their order; removing a key that is not there changes nothing.

### C. Writes

**Bindings.** The three binding types (ticket, document, comment) each keep the patch as a field of their own, taken from the input in `From<…Input>`, named in `fields` for the digest, and never recomputed: re-entry runs neither `prepare` nor `validate` (fact 9), so the patch must not live in anything `prepare` works out, such as the ticket binding's `options` (fact 8). The ticket and document bindings' `validate` runs the check of B and serializes a probe whose `unknown` is the patch applied to an empty mapping; the comment binding has no `validate`, so it runs the check in `prepare`, beside its author check (`bind/comment.rs:824-833`), and its probe needs a `created_at`. A `document move` builds the document binding with an empty patch.

**Tickets.** `TicketWriteOptions` gains the patch, empty by default. The binding copies its patch into the options it passes to the domain, after `prepare` or re-entry has set the relationship options. The domain applies the patch after the relationship options in both create and edit (fact 4), so in a new ticket the metadata keys follow `slug`, `parent` and `deps`. `holds` applies the same patch after the same options, as the domain does; since `Mapping` equality ignores order (fact 13) and the patch cannot name a relationship key, the comparison does not depend on that order. A lifecycle-closed ticket still refuses the save (fact 23).

**Documents.** `RepositoryService::save_document_with(request, DocumentWriteOptions)` takes the patch; `save_document` calls it with the default. The domain applies it in create (to the empty mapping) and edit (to the parsed file). The binding's `holds` compares `unknown` for a create and a save:

- a create holds when the file's `unknown` equals the patch applied to an empty mapping, exactly (with an empty patch: empty, as today);
- a save holds when applying the patch to the file's `unknown` changes nothing (with an empty patch: always, as today);
- a move does not compare it, as today.

**Comments.** `CommentAddInput` gains the patch, checked by the binding before the write. It reaches the comment write as a parameter of the crate-internal path (`publish_comment_with_config`, `checkpoint_comment_locally_with`); the binding calls a new crate-internal variant of `submit_comment_with` that takes it, and `submit_comment_with` keeps its signature and passes an empty patch, so its 9 test call sites do not change (fact 24). The public `SubmitCommentRequest` and `PublishCommentRequest` do not change, and the public `submit_comment` writes none (R-1). A new comment's `unknown` is the patch applied to an empty mapping. A retry that finds the file before its checkpoint compares its `unknown` with that, exactly, instead of requiring it empty (fact 6). `checkpoint_comment` drops its `unknown.is_empty()` clause (decision 10, fact 7), so the checkpoint search and `operation resume` accept a comment with extra keys; its other checks stay. `prove_comment_receipt` takes the intended `unknown` beside the body whenever it has a request, and refuses a committed comment whose `unknown` differs, as it refuses a different body (`OccupiedItemPath`); `operation resume`, which has no request, passes neither (R-20). A lifecycle-closed ticket still refuses the add (fact 23).

**Digests.** The digest of each of the five commands gains a `metadata` field, after its existing fields, only when the patch is not empty (R-2). Its value is `FieldValue::Text` of one canonical JSON text of the patch: an array of `[key, value]` pairs in entry order, a remove as `null`, map keys inside values in key order at every depth, no white space (R-3). A request without metadata digests exactly as in 0.2.2.

**Answers.** A refused patch answers `invalid_input` with no data, as a bad draft does, and writes nothing. A patch that changes nothing, sent with a save that changes nothing else, answers `already_applied`, as any no-op save does.

### D. CLI input

- `metadata` is an optional member of the `ticket create`, `ticket save`, `document create`, `document save` and `comment add` inputs. It must be a JSON object; anything else, `null` included, is `invalid_input` ("must be an object", R-9).
- Its members become the patch's entries in key order (fact 14): a value sets, `null` removes.
- The CLI runs the library's check while it reads the input, before any read that fills a save's draft. A refused key is named in human stderr, through `render::field` ("Input field `metadata.<key>` …"). With `--json` the answer is `invalid_input` with no detail (decision 12).
- `{}` is the same as leaving `metadata` out (R-3).
- A save whose only change is `metadata` still reads the item to fill its draft fields, as any save without them does (fact 14); `metadata` plays no part in deciding whether to read.
- Each of the five input schemas gains `"metadata": {"type": "object"}`, open, the only open object in an input schema. The per-kind refusals are not expressible in the schema subset the tests check, so the schema says only "object".
- The five documented example inputs (`tests/fixtures/cli_input_v1/{ticket_create,ticket_save,document_create,document_save,comment_add}.json`) gain a `metadata` member (R-17).

### E. Reads

**Human show.** `ticket show` and `document show` print one line per key of `unknown_metadata`, in the byte order of the keys (the show sorts them itself rather than trusting the map's order, which depends on `serde_json`'s `preserve_order`: planning amendment P-3), after the `Team:` line: `Metadata: <key> = <value>`, where the key and the compact JSON of the value both go through `render::field`, so no control character (Unicode category Cc) reaches the terminal, as for every other field (fact 20, R-15). The JSON read output does not change.

**Filter.** A `--metadata <key[=value]>` option joins `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` (the catalog's `TICKET_LIST` and `FILTER` sets) and `document list`. It is the one repeatable option: `verb_command` gives it `ArgAction::Append` by name (fact 18), and its summary says "repeatable; all must match". The text splits at its first `=`: a key alone asks for presence, and `key=` (an empty value) matches a key whose value is the empty string (planning amendment P-2).

- `parse::validate` refuses, as a usage error, an empty key, and a key that can never be in the listed kind's `unknown_metadata`: the keys table A names explicitly for that kind, which the parser or the read takes out (facts 2, 16). Other `manyhands_*` keys are allowed in a filter, since a hand-written file can hold them (R-10).
- The library gains a match type (key, optional text). `TicketFilter` gains a list of them, empty by default; `RepositoryService` gains a document list that takes them, and `list_documents` stays as it is.
- A presence match holds when `unknown_metadata` has the key, whatever its value, `null` included.
- A value match holds when the key's value is a string equal to the text; a number whose JSON text (`serde_json`'s `to_string`) equals it; a boolean whose `true` or `false` equals it; or a list with an element that matches by those rules. `null`, a map and a nested list never match a value.
- Every match must hold. Text compares exactly and case-sensitively, like `--status` (R-11).
- A nonconforming entry is still listed whatever the filter, as today (fact 17).

### F. Desktop

The desktop compiles with the new fields and sends empty patches. Its conflict-merge key lists (fact 28) are about which keys are struct fields, not which keys are owned, and stay as they are (R-14).

## Required outcomes

For each of the five writes where the row applies, built test-first:

| Case | Answer | Written |
| --- | --- | --- |
| A save's patch sets, changes and removes keys; a create's or an add's patch sets keys | `ok` | One checkpoint: the patch applied, every other key and the body as they were, in place |
| The same request again, after it finished | The stored answer | Nothing |
| The same request again, after a crash between the write and the checkpoint | `ok` | The checkpoint, once |
| A ticket create with `deps`, `parent` and a patch, crashed after its write and retried | `ok` | The checkpoint, once: the slug adopted, then the relationship options, then the patch, as the first attempt applied them |
| The same request ID with a different patch, after the first was accepted | `request_mismatch` | Nothing |
| A save whose patch changes nothing, with nothing else changed, of a ticket, or of a document whose file is already in canonical form | `already_applied` | Nothing |
| A stale token, and the file already as the patch intends and committed at the branch tip (save) | `already_applied` | Nothing |
| A stale token, and another writer changed a key the patch names (save) | `external_change` | Nothing |
| A create whose item already exists with no record of the request: the same patch / another patch | `already_applied` / `occupied_path` | Nothing |
| A `document move` of a document with extra keys | `ok` | The document at its new path, every key in place |
| A refused key, a remove in a create or add, too deep a value | `invalid_input`, the key named in human stderr only | Nothing |
| `"metadata": null`, or a non-object | `invalid_input` | Nothing |
| A lifecycle-closed ticket (ticket save, comment add) | `ticket_closed` | Nothing |
| A request recorded by 0.2.2, without metadata, retried by this build | As before the upgrade | As before |
| A comment with metadata in a repository with no publication remote | `ok`, publication pending | The comment, checkpointed once, its receipt proved |
| A comment retry that finds its file, before its checkpoint, with other extra keys | `occupied_path` | Nothing |
| A comment retry that finds an already committed checkpoint with other extra keys and no recorded receipt | `recovery_required`, as for a different body | Nothing |

A comment with metadata reaches `published` only over SSH. That is not built test-first here: the proof it depends on is covered by unit tests (Tests, 1), and the existing `comment_publication` target runs at review-ready.

## Rulings

Each ruling is a choice inside the owner's decisions, with its cost if wrong. (R-6 and R-8 of the first draft became decisions 11 and 12.)

- **R-1. Carrier.** The patch travels beside the drafts (Approaches, 2): the mutation inputs and their bindings hold it, the domain takes it through `TicketWriteOptions`, `DocumentWriteOptions` and a crate-internal comment parameter, and the public comment request types do not change. This ticket adds nothing to `TicketDraft`, `DocumentDraft` or the drafts store's `DraftFields`; how the desktop's drafts hold pending metadata is vh-j39te's. Cost if wrong: moving the patch into the drafts later changes library types and the digest's field list.
- **R-2. Digest only when not empty.** Cost if wrong (always adding it): every ticket, document and comment request recorded by 0.2.2 and retried after the upgrade answers `request_mismatch` instead of replaying.
- **R-3. `{}` equals absent, and the digest text is canonical.** Maps inside values digest the same whatever order the caller's map keeps; the order of the top-level entries is part of the request, since it decides where new keys land (R-4). Cost if wrong: a desktop and a CLI retry of one request disagree.
- **R-4. New keys follow the existing unknown keys, in entry order; the CLI's entries are in key order.** Cost if wrong: only the order of keys in the file.
- **R-5. Nested map keys are written in key order.** Cost if wrong: a hand-ordered nested map that is set to a different value is reordered.
- **R-7. Entries that do not read back equal are refused.** A guard: no JSON key or value is known to fail (review round 1 read `serde_yaml`'s quoting of `"06"`, `"true"`, `"null"`, `"~"`, `""`, `"1e3"`, `"inf"`, dates, NUL and CR, integers and floats), but one that did would make every retry read as an external change. Cost if wrong: none beyond the check's time.
- **R-9. `"metadata": null` is refused.** Null for the whole field has no meaning; leaving it out does. Cost if wrong: minor.
- **R-10. A filter on a key the kind's `unknown_metadata` can never hold is a usage error,** not an empty list; other `manyhands_*` keys may be filtered on. Cost if wrong: a script that expected an empty list gets exit 2.
- **R-11. The filter's number text is `serde_json`'s.** `3`, `-2` and `3.5` match as written; a float such as `1e300` matches only as `serde_json` prints it. Cost if wrong: an unusual float is hard to filter on.
- **R-12. `document move` takes no metadata.** A move carries the file's keys through.
- **R-13. A comment's `author` is owned,** because conflict resolution treats it as fixed (fact 21).
- **R-14. The desktop's conflict-merge lists stay.**
- **R-15. Human show's line format** is `Metadata: <key> = <compact JSON>`, escaped. Cost if wrong: only human output, which is not a stable contract.
- **R-16. A remove removes, whatever the stored value.** A read reports a value JSON cannot hold as `null` (fact 16), so a caller that sends back the whole `unknown_metadata` it read would remove such keys. Nothing guards that; the RFC amendment and the skills say to send only the keys you change. Cost if wrong: a careless caller loses a hand-written value it never meant to touch.
- **R-17. The documented examples carry `metadata`.** The CLI contract's C3 and C4 evidence runs them through the binary, so the new input has a documented example (E-6). Cost if wrong: one more key in five fixtures.
- **R-18. Skills.** The new text says what it needs, in the skills' existing manner: "on a build with front-matter metadata (vh-4wqvr)", and what 0.2.2 answers instead (`invalid_input` for `metadata`, `usage_error` for `--metadata`). The `Minimum CLI version` line is raised at release, not here (fact 25). `skills/` and `.agents/skills/` get the same text (fact 27).
- **R-19. Setting an equal value leaves the stored one,** so a hand-ordered nested map is not reordered by a write that repeats it. Cost if wrong: only order.
- **R-20. The comment receipt proof compares the patch as it compares the body.** With a request (a first call or a retry), a committed comment whose `unknown` differs from the patch applied to an empty mapping is `OccupiedItemPath`, as a different body is; `operation resume` has no request and compares neither. Cost if wrong: without it, a hand edit of a key between a comment's write and its checkpoint would be published as `ok`.

## Tests

The cheapest layer that catches each regression (AGENTS.md, Testing Strategy):

1. **Library unit tests, table-driven** (default layer):
   - the owned-key table against `parse_item` (A);
   - the check: each refusal of B, one row each, per kind and verb, with the first failing entry reported;
   - conversion and round trip: strings that YAML would read as another type (`"06"`, `"true"`, `"null"`, `"~"`, `""`, `"2026-12-04"`), integers, negative integers, `1.0`, floats, booleans, a list, a nested map with keys out of order, a nested `null`, depth 64 and 65;
   - apply: set an absent key (after the unknown keys, before `id` once serialized), set a different value (in place), set an equal value with nested keys in another order (left as stored), remove (later keys keep their order), remove an absent key;
   - the filter rule: one table over string, number, boolean, list, nested list, map, `null`, presence of a `null` value, and two matches;
   - the digest: a request with no metadata digests exactly as before, pinned by hex values computed on the base commit for one input of each of the five commands; `{}` digests as absent; two patches whose nested maps differ only in order digest the same;
   - the comment proof: `checkpoint_comment` accepts a comment with extra keys and still refuses a wrong message, parent or path; `prove_comment_receipt` with a request refuses a checkpoint whose extra keys differ from the patch and accepts one that matches, and without a request accepts either (`src/repository/comment_publication_tests.rs`).
2. **Non-SSH integration** (`tests/local_authoring`, `tests/mutation_replay`, `tests/mutation_relationships`, `tests/cli`), extending existing modules: the rows of "Required outcomes" for tickets and documents, and for comments in a repository with no publication remote; and for the CLI:
   - each verb's `metadata` input; `{}`; `"metadata": null` and a non-object;
   - a refused key named and escaped in human stderr and unnamed in JSON;
   - a refused patch sent to the binding directly (`invalid_input`, nothing written), which the CLI's own check otherwise hides;
   - `--metadata` on each list verb, repeated, presence, and the usage errors for an empty key and an owned key;
   - human `show` lines, with a C1 control (U+009B) in a value;
   - the documented examples and the skills' examples run and validate (existing tests).
3. **SSH:** no new case. Nothing here depends on the transport. The existing `comment_publication`, `mutation_remote` and `cli_remote` targets run at review-ready.

## Named edits to pre-existing tests

- **E-1.** `tests/cli/input_schemas.rs` `assert_closed`: allow `/properties/metadata` in the five input schemas, by a list like `tests/read_contract.rs`'s `OPEN_OBJECTS`. Every other object stays required closed.
- **E-2.** `TicketFilter` literals `tests/cli/content.rs:443` and `tests/read_items.rs:1342` add the empty metadata list. Nothing else changes.
- **E-3.** The full literals in test code of `TicketWriteOptions` (6), `TicketCreateInput` (14), `TicketSaveInput` (15), `DocumentCreateInput` (4), `DocumentSaveInput` (9) and `CommentAddInput` (13) add the empty patch (fact 24). Nothing else changes. The plan lists each site.
- **E-4.** Help goldens `tests/fixtures/cli_v1/help_root.json`, `help_resource_ticket.json` and `help_ticket_list.json` gain the `--metadata` option where the verbs declare it. Nothing else changes.
- **E-5.** `src/bin/manyhands-cli/catalog_tests.rs` `catalog_publishes_only_the_available_verbs_options_and_requirements` expects `--metadata` on `document list` and the four ticket list verbs. Nothing else changes.
- **E-6.** `tests/cli/discussion.rs` `the_input_schema_has_two_required_fields_and_two_optional_and_is_closed` expects the example's fields with `metadata` added; the test's name and its closed-schema assertions follow the schema's new optional, open member. Nothing else changes.
- **E-7.** `src/repository/mutation/bind/comment_tests.rs:117`, a full `CommentAddBinding` literal, adds the empty patch. Nothing else changes.

The plan's Task 0 re-checks this list against the merged base and names any other test whose assertion breaks.

## Document amendments

- **Canonical RFC**, "Markdown Front Matter": an amendment (2026-12-04, vh-4wqvr) stating that create, save and add may write keys Manyhands does not define; which keys it owns per kind; that the `manyhands_` prefix is reserved; the key rules of decision 11; where a new key is placed; that nested map keys are written in key order; and that a caller sends only the keys it changes (R-16).
- **CLI contract RFC**:
  - "Input objects are closed" (`:419`), the C3 count "nine closed input schemas" (`:425`) and its "Unknown fields … are refused" sentence (`:430`), the C4 count "two closed input schemas" (`:454`) and C5's "exactly one closed" schema per verb (`:516`): `metadata` is the one open object;
  - the rule that "`null` clears only a documented nullable field" (`:70`): a `null` inside `metadata` removes a key;
  - the C3 rows for `document create`, `document save`, `ticket create` and `ticket save`, and the C4 row for `comment add` (`:461`);
  - "Save patch and replay limits" (`:817`): `metadata` is a patch the library applies, never filled from a read;
  - the command taxonomy rows (`:166-180`) of the five writes, of `document list` and of `ticket list`, with `--metadata` in the second column (fact 25);
  - "List ordering" (`:331`) for `--metadata`;
  - "JSON v1 and human output" for the `Metadata:` lines;
  - the C3 and C4 evidence sections, whose examples now carry `metadata` (R-17).
- **Ticket relationships RFC**: "Queries" (`:232`) and the CLI table's rows for `ticket ready`, `ticket blocked` and `ticket plan` (`:271`, `:275`; `tests/cli/inventory.rs` reads this table too): ready, blocked and plan also take `--metadata`; and the "closed `--input` objects" sentence (`:298`).
- **Skills**, in `skills/` and `.agents/skills/` (R-18): `manyhands-tickets` and `manyhands-documents` (create and save tables, an example, and "send only the keys you change"), `manyhands-comments` (add table), `manyhands-finding-work` (the list filters, "`document list` has no filters", the `show` output), `manyhands-overview/references/cli-conventions.md` ("Unknown fields are rejected") and `manyhands-overview/references/errors-and-exit-codes.md` (the `invalid_input` and `usage_error` rows).

## Verification

The static gates across the tree; the fast tier; and, once at review-ready, the SSH targets AGENTS.md's table selects for the paths this changes: `mutation_remote` (`src/repository/mutation/`), `comment_publication` (`src/repository/comment_publication*`) and `cli_remote` (`comment add` in `src/bin/manyhands-cli/`).

## Risks

- **Replay across the upgrade** (R-2): the pinned digest test guards it.
- **The patch lost on re-entry**: guarded by keeping it as a binding field (C, Bindings) and by the crash row of "Required outcomes".
- **Build-dependent map order**: `preserve_order` differs between builds (fact 26); sorting at conversion and in the digest text removes the difference, and tests must not depend on `serde_json` map order (R-3, R-5).
- **Literal churn**: 64 test-code literals change mechanically (E-2, E-3, E-7), which is noisy to review; the plan keeps them in one commit of their own.
- **The comment proof**: dropping one clause widens what the receipt proof and the checkpoint search accept (decision 10); the commit's message, parent and single added path still pin it, and the `comment_publication` target runs at review-ready.

## Known limits

- A hand-written file's known keys still move after its unknown keys on its first save (fact 3); unchanged.
- The JSON answer of a refused key does not name it (decision 12).
- A key holding `=` written by hand cannot be named by the filter, and Manyhands will not write one (decision 11).
- Sending back a read's `unknown_metadata` whole removes the keys it reported as `null` (R-16).
- A lifecycle-closed ticket's metadata is changed only by hand (Non-goals).
- Comments have no human show, so their metadata shows only in `comment list --json`.

## Left to the builder

- The names of the patch, match and options types, and whether the patch type lives in `canonical` or `repository`.
- How the CLI maps a check failure to an input error, as long as human stderr names the key.
- The exact wording of the help summary and of the human error.
- How the comment parameter reaches `checkpoint_comment_locally_with` (an `#[allow(clippy::too_many_arguments)]` as `continue_comment_publication` has, or a small struct).

## Review record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | vh-j39te already covered the library and CLI | Decision | Owner: new ticket; vh-j39te narrowed and depends on it (decision 7) | vh-j39te `14161bac` |
| Planning research | Comments bring in the retry path and an SSH target | Decision | Owner kept comments (decision 8) | Facts 6, 22 |
| Planning research | Refusals cannot be named in JSON without a new contract | Decision | Decision 12 | Fact 14 |
| Planning research | A digest field added unconditionally breaks replay of 0.2.2 requests | Ruling | R-2 | Fact 12 |
| Planning comment `01M90EKT…` | Said the catalog and help schema "need extending" for a repeatable flag | Settled | Not needed: `ArgAction::Append` by name, no schema change | Fact 18 |
| Review round 1, source and feasibility (draft `48a52c7c`) | 1 Blocking, 4 Important, 5 Minor | — | All applied; Blocking 1 became decision 10 | Rows below |
| Review round 1, contract and consistency (draft `48a52c7c`) | 3 Blocking, 9 Important, 2 Minor | — | All applied; Blocking 1 became decision 11 | Rows below |
| Round 1 source 1 | `checkpoint_comment` refuses a comment with extra keys, so it is never published | Decision | Decision 10 | Fact 7 |
| Round 1 source 2 | A patch kept in `options` is lost on re-entry | Settled | C, Bindings: its own field | Facts 8, 9 |
| Round 1 source 3 | Compact JSON can hold C1 controls | Settled | E: value through `render::field` | Fact 20 |
| Round 1 source 4, contract 9 | Missed test breaks and wrong literal counts | Settled | E-3 corrected, E-5 and E-6 added | Facts 24, 25 |
| Round 1 source 5, contract 6 | Sending back a read deletes unrepresentable keys | Ruling | R-16, documented | Fact 16 |
| Round 1 contract 1 | Key rules contradicted decision 1 | Decision | Decision 11 | — |
| Round 1 contract 2 | R-1 contradicted vh-j39te's drafts scope | Settled | R-1 reworded | vh-j39te ticket |
| Round 1 contract 3 | `cli_remote` missing from verification | Settled | Added | AGENTS.md SSH table |
| Round 1 contract 4 | Decisions 8 and 9 not in a ticket comment | Settled | Recorded with 10–12 in ticket comment `01M90J4HQGRSC0ACGQYQ4RFHFX` | — |
| Round 1 contract 5 | R-10 wrong for `manyhands_*` keys | Ruling | R-10 narrowed | Fact 2 |
| Round 1 contract 7 | Closed tickets not addressed | Settled | Non-goals, C, Known limits | Fact 23 |
| Round 1 contract 8, source 6 | CLI contract amendments incomplete | Settled | Listed in full | Document amendments |
| Round 1 contract 10, 11 | No outcome table; CLI-only rules untested | Settled | "Required outcomes"; Tests rows | — |
| Round 1 contract 12 | Skills marking and mirror undecided | Ruling | R-18 | Facts 25, 27 |
| Round 1 contract 13, source 8, 10 | Ambiguities: strict create, integers, first failure, check before fill, equal values, probes, presence of `null`, key order, whole-entry round trip | Settled | B, C, D, E, R-19 | — |
| Round 1 contract 14 | Counts and wording | Settled | Size line, E wording, fact 28 | — |
| Round 1 source 9 | `preserve_order` is on in every desktop-feature build | Settled | Fact 26 | GPUI manifest |
| Round 1 source 7 | The comment parameter makes `publish_comment_with_config` trip `clippy::too_many_arguments` | Settled | Left to the builder | — |
| Review round 2, scoped re-review with adversarial brief (revision `72d42a8e`) | 0 Blocking, 2 Important, 7 Minor | — | All applied; these edits had no independent review | Rows below |
| Round 2, 1 | The receipt proof compares the body with the request but would not compare the patch | Ruling | R-20; decision 10's wording corrected | Fact 7 |
| Round 2, 2 | `CommentAddBinding` literal and 9 `submit_comment_with` call sites missed; count 63, not 61 | Settled | E-7; `submit_comment_with` keeps its signature (C, Comments); counts corrected | Fact 24 |
| Round 2, 3, 4, 5 | Outcome rows over-stated or missing; `published` not reachable without SSH | Settled | "Required outcomes" rewritten | — |
| Round 2, 6 | Three binding types, not five; the comment binding has no `validate`; moves | Settled | C, Bindings | — |
| Round 2, 7 | Decisions 8–12 not yet in a comment; source 7 had no row | Settled | Recorded in ticket comment `01M90J4HQGRSC0ACGQYQ4RFHFX`; row added | — |
| Round 2, 8 | Ready, blocked and plan rows are in the relationships RFC's CLI table | Settled | Document amendments | Relationships RFC `:271`, `:275` |
| Round 2, 9 | `render::field` escapes Cc only | Settled | E, Human show | `render.rs:245-254` |
| Implementation plan, planning amendments | P-1 a top-level `null` set refused; P-2 `key=` matches the empty string; P-3 human show sorts keys itself | Decision | Approved by the owner with the plan, 2026-12-04; applied in B and E | Plan `c4294c88` |
| Execution, Task 5 review | A retry that finds an already committed checkpoint with other extra keys answers `recovery_required` end to end, as a different body does today | Ruling | "Required outcomes" split into two rows; recovery unchanged in kind | Execution ledger, Task 5 |
