---
id: 01M90FST78CE4J2MCZDAH36FC2
title: 'Design: Project-Defined Front-Matter Fields'
manyhands_managed: true
manyhands_kind: document
---
# Design: Project-Defined Front-Matter Fields

Ticket: vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`). Status: **draft**, not yet reviewed or approved. Base: main `54e47e5c` (0.2.2). Size: a medium change across the library, the CLI, two RFCs and five skills; no desktop behaviour changes.

## Intent

Projects keep their own front matter on items: this repository's tickets carry `wave` and `cycle`, its documents carry `date`, `author`, `status` and `tags`, and other projects want a priority, a component or an estimate. Manyhands already keeps such keys through every save, and reads already report them as `unknown_metadata`, but nothing can write them: `ticket create`, `ticket save`, `document create`, `document save` and `comment add` accept only the keys Manyhands defines. Today the only way in is to edit the file by hand outside Manyhands and save over it. This change lets those five writes set, change and remove a project's own keys, lets lists filter by them, and prints them in human `show` output.

## Decisions (owner, 2026-12-04, in the planning chat; recorded in ticket comment `01M90EKTH7NW4XFM4JBK88VBHD`)

1. **Free-form keys now.** Any key Manyhands does not own may be written. Declaring a repository's fields in `.manyhands/config.toml` is vh-wahys (`01M90DJNSAKDKAE9PQZT1Q04NX`), which builds on this ticket; the two are not mutually exclusive.
2. **Values are JSON values**, as reads report them: string, number, boolean, list or map, written as the matching YAML. Null removes a key.
3. **The input is an optional `metadata` object**, merged key by key: a key sent is set, null removes it, a key left out stays as it is. Create and add refuse null.
4. **Refused keys:** the keys Manyhands owns for that kind of item, and any key starting with `manyhands_`.
5. **Also in scope:** human `ticket show` and `document show` print the fields; `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` and `document list` filter by them; `comment add` takes `metadata`.
6. **The filter** is `--metadata key=value`, or `--metadata key` for presence, repeatable, every one must match, by text: a string matches equal text, a number or boolean its JSON spelling, a list any of its elements.
7. **vh-j39te** (`01M5X0YK5JQSMEZH59K38X8458`) keeps the desktop details sheet and the drafts store, drops the library and CLI parts (moved here) and depends on this ticket.
8. **Comments stay in scope** after the owner was told they bring in the comment retry path and the `comment_publication` SSH target.
9. **Design documents:** this design and an implementation plan, as managed documents, with no Cycle document, as vh-f3wts did.

## Goals

- The five writes take `metadata`, in the library and the CLI, with the same rules in both.
- Every key the write does not name keeps its value and its place in the file, as today.
- A write that changes nothing is `already_applied`, and a retry of the same request replays, as today.
- A request recorded by 0.2.2 still replays after the upgrade.
- Lists filter by metadata; human `show` prints it.
- The RFCs and skills describe the new input, filter and output.

## Non-goals

- No declared fields, types, vocabularies or defaults (vh-wahys).
- No desktop editing and no draft-file change (vh-j39te). The desktop compiles and sends no metadata.
- No `metadata` on `document move`, `document repair`, `ticket repair` or `ticket slug-assign`. A repair already writes the whole file.
- No change to how unknown keys are read, ordered or stored in the index, and no change to the JSON read output.
- No change to comments' human output (`comment list` prints no bodies and gets no metadata lines).

## Facts checked

Read on main `54e47e5c`. Line numbers are approximate where marked `~`.

1. The canonical RFC requires preservation: "A conforming implementation MUST preserve unknown front-matter keys and user-authored Markdown body content during a read-modify-write operation" (`docs/RFC/canonical-content-and-comment-schema.md:39-41`) and "values not listed here are permitted and MUST be preserved" (`:141-143`). No RFC reserves a key prefix.
2. `canonical::parse_item` (`src/canonical.rs:505`) takes each key it defines out of the front-matter mapping and leaves the rest in the item's `unknown: Mapping` (`Document` `:157`, `Ticket` `:173`, `Comment` `:463`). A ticket's `slug`, `parent` and `deps` stay in `unknown` (`RELATIONSHIP_KEYS`, `:192`). A comment's `created_by` is taken only when it is a non-empty string with no NUL (`comment_author`, `:1194`).
3. `canonical::serialize_item` (`:977`) clones `unknown`, then inserts the known keys, ending with `manyhands_managed` and `manyhands_kind`, so the file holds the unknown keys first, in their order, then the known keys. `remove_known` uses `shift_remove`, so the keys after a removed one keep their order (`:1307-1311`). `insert_known` overwrites a same-named key in place (`:1313`).
4. A ticket edit sets the six draft fields on the parsed file and then applies `TicketWriteOptions` to `unknown` with `apply_ticket_write_options` (`src/repository.rs:245`, `~:3416-3443`): a replaced key keeps its place and a new one follows the others. A ticket create starts from an empty mapping plus `slug`, `parent` and `deps` (`~:3369-3412`).
5. A document create starts from an empty `unknown` (`:2960`); a document edit sets only `title` and `body` on the parsed file (`~:3016-3017`).
6. A new comment's `unknown` is empty (`:3876`). A comment add that finds its file already there (a retry) refuses it as `OccupiedItemPath` unless the file's `unknown` is empty (`:3843-3853`, the check at `:3848`).
7. The ticket binding's `holds` (`src/repository/mutation/bind/ticket.rs:296`) rebuilds the intended file as the domain does (the draft's fields, then the relationship options) and compares the whole `canonical::Ticket`, `unknown` included. `validate` (`:351`) serializes a probe whose `unknown` is empty. `fields` (`:803`) names every binding and draft field exhaustively for the digest.
8. The document binding's `holds` (`bind/document.rs:311`) requires `unknown` to be empty for a create and does not compare it for a save or a move. `validate` (`:341`) probes with an empty `unknown`. The digest is built in `fields` (`:846`).
9. The comment binding has no `holds`. Its digest (`bind/comment.rs:~796-812`) covers `comment_id`, `parent_id`, `body` (as bytes) and `created_by`.
10. `FieldValue` (`src/repository/mutation/identity.rs:128`) has no map variant. `IntentDigestBuilder::field` (`:217`) always feeds the field's name and a tag (`Absent` is tag 0), so a field added to a binding's digest changes every digest of that command, absent or not. A stored digest is compared on replay, and a mismatch answers `request_mismatch` (agent-reported: `reply.rs:74-79`, `replay.rs:154`). The only version is the domain string `manyhands request v1` (`:140`).
11. `serde_yaml::Mapping` derives `PartialEq` over an `IndexMap`, so two mappings with the same entries in another order are equal (`serde_yaml-0.9.34/src/mapping.rs:13`).
12. The CLI reads input into its own `Json` tree whose objects are `BTreeMap`s (`src/bin/manyhands-cli/input.rs:~281-290`), so an object's keys arrive sorted, and a duplicate key is refused at any depth. `InputObject::only` refuses an unknown field as `UnknownField`; its detail ("Unknown input field: …") is printed only by human failure output, and the JSON envelope carries no detail (`render.rs:128-137`).
13. The input schemas are closed. `tests/cli/input_schemas.rs` `assert_closed` (`:433`) requires `additionalProperties: false` on every object, recursively; the test validator itself treats a missing `additionalProperties` as open (`tests/support/schema.rs:226`).
14. Reads report unknown keys as `unknown_metadata` (`ItemDto`, `CommentDto`), JSON with keys sorted at every depth (`src/repository/discovery.rs:382-412`). A container nested deeper than `MAX_UNKNOWN_METADATA_DEPTH` = 64, "counting a top-level key's own value as 1", reads as `null` and flagged (`:320-328`). The output schemas declare `unknown_metadata` an open object, one of five allowed (`tests/read_contract.rs:479`).
15. `TicketFilter` (`src/repository/read/items.rs:82`) derives `Default`; `matches` compares exact text, and a nonconforming entry is never removed by a filter. `list_items` takes `Option<&TicketFilter>` and `list_documents` passes `None` (`:2476`). Each `StoredItem` holds its parsed `unknown: UnknownMetadata` (`:229`, `:1068-1082`), so a filter needs no extra read.
16. The CLI builds every verb's flags from `catalog::OptionSpec` (`catalog.rs:33`: name, value, required, summary) with `ArgAction::Set` (`parse.rs:72-100`), and the root sets `args_override_self(true)` (`parse.rs:41`). Clap 4.6.7's `ArgAction::Append` does not apply self-override (`clap_builder-4.6.7/src/parser/parser.rs:1226-1240`), so one flag can be made repeatable by name without a catalog or help-schema change. The help option schema is closed: `name`, `value`, `required`, `summary` (`schemas/v1/cli_help_option.schema.json`).
17. `parse::validate` (`parse.rs:~200-229`) returns a usage error for flag combinations after parsing (`--ready` with `--blocked`).
18. Human `item_show` (`src/bin/manyhands-cli/human.rs:366`) prints no unknown metadata.
19. Conflict resolution keeps a comment's `created_by` and `author` unknown keys fixed (`src/repository/integration/validate.rs:267-275`).
20. A resume takes up a comment only once it is checkpointed; a write that stopped before that needs its original request, whose input no record holds (`src/repository/mutation/bind/resume.rs:25-40`, `:205-213`). So `metadata`, like the body, travels in the request.
21. Struct literals that name every field, which a new field breaks: `TicketFilter` (`src/bin/manyhands-cli/dispatch.rs:53`, `tests/cli/content.rs:443`, `tests/read_items.rs:1342`); `TicketWriteOptions` (6 in tests); `TicketCreateInput` (9 src, 9 tests); `TicketSaveInput` (14, 5); `DocumentCreateInput` (3, 3); `DocumentSaveInput` (9, 3); `CommentAddInput` (6, 9); `TicketDraft` (44, 22); `DocumentDraft` (29, 31); `SaveDocumentRequest` (13, 27); `SubmitCommentRequest` (12, 13).
22. The desktop's conflict merge keeps its own lists of the keys that are struct fields (`src/desktop/model/conflict/merge.rs:103-114`); relationship keys are not in them.
23. On main, 32 closed tickets carry `wave` and 25 `cycle`; 194 documents carry `date` and `author`, 174 `status`, 2 `tags`.

## Approaches

Where the library carries the patch:

1. **In the drafts** (`TicketDraft`, `DocumentDraft`). Natural for vh-j39te's sheet, but the drafts have 126 full literals (fact 21) and are the desktop's whole-field model, while metadata is a patch.
2. **Beside the drafts, as relationship writes are** (picked). Tickets carry it in `TicketWriteOptions`, which is already the relationship patch and has a `Default` that changes nothing; documents get a `DocumentWriteOptions` and `save_document_with`; comments pass it through crate-internal functions. The mutation inputs gain one field each. About 37 test literals change (E-2, E-3), all by adding the empty value.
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

**Check.** One public library function checks a patch for a kind and a verb, and answers the first problem with the key it concerns. The binding runs it and answers `invalid_input`; the CLI runs it first so that human output names the key (R-8). A patch is refused when:

1. a key is empty, holds a control character, or holds `=` (R-6);
2. a key is owned for the kind (table A);
3. a key appears twice;
4. a create or an add removes a key;
5. a value nests a list or map deeper than 64, counting the value itself as 1, as the read side counts (fact 14);
6. a value does not read back equal after it is written as YAML and parsed again (R-7).

**Conversion.** JSON null, boolean, string, list and map become the YAML value of the same kind. A number becomes a YAML integer when it is an integer (`i64` when negative, else `u64`) and a float otherwise. A map's keys are written in key order at every depth, whatever order the caller's map keeps (R-5): `serde_json`'s `preserve_order` feature is on in the desktop build only.

**Apply.** Entries apply in order to the item's `unknown` mapping. A set replaces an existing key's value in place, or appends a new key after the existing unknown keys; since `serialize_item` writes Manyhands' own keys after the unknown ones, a new key lands before `id`. A remove takes the key out with `shift_remove`, so the keys after it keep their order; removing a key that is not there changes nothing.

### C. Writes

**Tickets.** `TicketWriteOptions` gains the patch, empty by default. The domain applies it after the relationship options in both create and edit (fact 4), so in a new ticket the metadata keys follow `slug`, `parent` and `deps`. `TicketCreateInput` and `TicketSaveInput` gain the patch; the binding keeps it, applies it in `holds` after the options exactly as the domain does, and runs the check in `validate`, whose probe now carries the patch's set values.

**Documents.** `RepositoryService::save_document_with(request, DocumentWriteOptions)` takes the patch; `save_document` calls it with the default. The domain applies it in create (to the empty mapping) and edit (to the parsed file). `DocumentCreateInput` and `DocumentSaveInput` gain the patch. The binding's `holds` compares `unknown` for a create and a save: the file is as intended when applying the patch to the file's `unknown` changes nothing (a create applies it to an empty mapping). A move still does not compare it. With an empty patch this is today's behaviour: applying nothing changes nothing.

**Comments.** `CommentAddInput` gains the patch, checked by the binding before the write. It reaches the comment write through the crate-internal path (`submit_comment_with`, `checkpoint_comment_locally_with`) as a parameter; the public `SubmitCommentRequest` and `PublishCommentRequest` do not change, and the public `submit_comment` writes none (R-1). A new comment's `unknown` is the patch applied to an empty mapping. A retry that finds the file compares its `unknown` with that instead of requiring it empty (fact 6). Recovery is unchanged in kind: like the body, the patch is in the request, and a resume takes up only a comment already checkpointed (fact 20).

**Digests.** Each of the five bindings adds a `metadata` field to its digest, after its existing fields, only when the patch is not empty (R-2). Its value is `FieldValue::Text` of one canonical JSON text of the patch: an array of `[key, value]` pairs in entry order, a remove as `null`, map keys in key order at every depth, no white space (R-3). A request without metadata digests exactly as in 0.2.2.

**Answers.** A refused patch answers `invalid_input` with no data, as a bad draft does. A patch that changes nothing, sent with a save, answers as any no-op save does (`already_applied` when nothing else changes). A write that sets a value already there is the same.

### D. CLI input

- `metadata` is an optional member of the `ticket create`, `ticket save`, `document create`, `document save` and `comment add` inputs. It must be a JSON object; anything else, `null` included, is `invalid_input` ("must be an object", R-9).
- Its members become the patch's entries in key order (fact 12): a value sets, `null` removes.
- The CLI runs the library's check before the request is sent, so a refused key is named in human stderr ("Input field `metadata.<key>` …"). With `--json` the answer is `invalid_input` with no detail, as for every input error today (R-8).
- `{}` is the same as leaving `metadata` out (R-3).
- Each of the five input schemas gains `"metadata": {"type": "object"}`, open, the only open object in an input schema. The per-kind refusals are not expressible in the schema subset the tests check, so the schema says only "object".

### E. Reads

**Human show.** `ticket show` and `document show` print one line per key of `unknown_metadata`, in its key order, after the `Team:` line: `Metadata: <key> = <value>`, the key through `render::field` and the value as compact JSON (R-15). Nothing else in the human or JSON output changes.

**Filter.** A `--metadata <key[=value]>` option joins `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` (the catalog's `TICKET_LIST` and `FILTER` sets) and `document list`. It is the one repeatable option: `verb_command` gives it `ArgAction::Append` by name (fact 16), and its summary says "repeatable; all must match". The text splits at its first `=`: a key alone asks for presence.

- `parse::validate` refuses, as a usage error, an empty key, and a key the listed kind owns (table A), which would never match (R-10).
- The library gains a match type (key, optional text). `TicketFilter` gains a list of them, empty by default; `RepositoryService` gains a document list that takes them, and `list_documents` stays as it is.
- A match holds when the item's `unknown_metadata` has the key and, if a value was given, the value matches: a string equal to the text; a number whose JSON text (`serde_json`'s `to_string`) equals it; a boolean whose `true` or `false` equals it; a list with an element that matches by those rules. `null`, a map and a nested list never match a value. Every match must hold. Text compares exactly and case-sensitively, like `--status` (R-11).
- A nonconforming entry is still listed whatever the filter, as today (fact 15).

### F. Desktop

The desktop compiles with the new fields and sends empty patches. Its conflict-merge key lists (fact 22) are about which keys are struct fields, not which keys are owned, and stay as they are (R-14).

## Rulings

Each ruling is a choice inside the owner's decisions, with its cost if wrong.

- **R-1. Carrier.** The patch travels beside the drafts (Approaches, 2), never inside `TicketDraft`, `DocumentDraft` or `DraftFields`. Cost if wrong: vh-j39te wants it in the draft; moving it there later changes desktop-side types only.
- **R-2. Digest only when not empty.** Cost if wrong (always adding it): every ticket, document and comment request recorded by 0.2.2 and retried after the upgrade answers `request_mismatch` instead of replaying.
- **R-3. `{}` equals absent, and the digest text is canonical.** Two callers that send the same patch get the same digest, whatever their map order. Cost if wrong: a desktop and a CLI retry of one request disagree.
- **R-4. New keys follow the existing unknown keys, in entry order; the CLI's entries are in key order.** Cost if wrong: only the order of keys in the file.
- **R-5. Nested map keys are written in key order.** Cost if wrong: a hand-ordered nested map that is set again is reordered.
- **R-6. A key is non-empty, holds no control character and no `=`.** `=` is refused so that the filter can name every key Manyhands writes. Cost if wrong: a project that wants `=` in a key must edit by hand, and cannot filter on it.
- **R-7. Values that do not read back equal are refused.** A guard: no JSON value is known to fail, but a value that did would make every retry read as an external change. Cost if wrong: none beyond the check's time.
- **R-8. Refusals are named in human output only.** The JSON envelope has no detail for any input error today, and this change does not add one. Cost if wrong: a JSON caller reruns without `--json` to learn the key, as the skills already tell it to.
- **R-9. `"metadata": null` is refused.** Null for the whole field has no meaning; leaving it out does. Cost if wrong: minor.
- **R-10. A filter on an owned key is a usage error,** not an empty list. Cost if wrong: a script that expected an empty list gets exit 2.
- **R-11. The filter's number text is `serde_json`'s.** `3`, `-2` and `3.5` match as written; a float such as `1e300` matches only as `serde_json` prints it. Cost if wrong: an unusual float is hard to filter on.
- **R-12. `document move` takes no metadata.** A move carries the file's keys through.
- **R-13. A comment's `author` is owned,** because conflict resolution treats it as fixed (fact 19).
- **R-14. The desktop's conflict-merge lists stay.**
- **R-15. Human show's line format** is `Metadata: <key> = <compact JSON>`. Cost if wrong: only human output, which is not a stable contract.

## Tests

The cheapest layer that catches each regression (AGENTS.md, Testing Strategy):

1. **Library unit tests, table-driven** (default layer):
   - the owned-key table against `parse_item` (A);
   - the check: each refusal of B, one row each, per kind and verb;
   - conversion and round trip: strings that YAML would read as another type (`"06"`, `"true"`, `"null"`, `"2026-12-04"`), integers, negative integers, floats, booleans, a list, a nested map with keys out of order, a nested `null`, depth 64 and 65;
   - apply: set an existing key (keeps its place), set a new key (after the unknown keys, before `id` once serialized), remove (later keys keep their order), remove an absent key;
   - the filter rule: one table over string, number, boolean, list, nested list, map, `null`, presence and two matches;
   - the digest: a request with no metadata digests exactly as before, pinned by hex values computed on the base commit for one input of each of the five commands; `{}` digests as absent; two patches with nested maps in different orders digest the same.
2. **Non-SSH integration** (`tests/local_authoring`, `tests/mutation_replay`, `tests/cli`), extending existing modules:
   - ticket and document create and save with metadata: values written, other keys and the body kept, a no-op patch `already_applied`, a stale token with a changed patch `external_change`, a retry of the same request replays;
   - comment add with metadata, and its retry finding the file;
   - CLI: each verb's `metadata` input, a refused key named in human stderr and unnamed in JSON, `--metadata` on each list verb with repeats, human `show` lines;
   - the schema examples and the skills' examples validate (existing tests).
3. **SSH:** no new case. Nothing here depends on the transport.

## Named edits to pre-existing tests

- **E-1.** `tests/cli/input_schemas.rs` `assert_closed`: allow `/properties/metadata` in the five input schemas, by a list like `tests/read_contract.rs`'s `OPEN_OBJECTS`. Every other object stays required closed.
- **E-2.** `TicketFilter` literals `tests/cli/content.rs:443` and `tests/read_items.rs:1342` add the empty metadata list. Nothing else changes.
- **E-3.** Full literals in `tests/` of `TicketWriteOptions` (6), `TicketCreateInput` (9), `TicketSaveInput` (5), `DocumentCreateInput` (3), `DocumentSaveInput` (3) and `CommentAddInput` (9) add the empty patch. Nothing else changes. The plan lists each site.
- **E-4.** Help goldens `tests/fixtures/cli_v1/help_root.json`, `help_resource_ticket.json` and `help_ticket_list.json` gain the `--metadata` option where the verbs declare it. Nothing else changes.

The plan's Task 0 re-checks this list against the merged base and names any other test whose assertion breaks.

## Document amendments

- **Canonical RFC**, "Markdown Front Matter": an amendment (2026-12-04, vh-4wqvr) stating that create, save and add may write keys Manyhands does not define, which keys it owns per kind, that the `manyhands_` prefix is reserved, where a new key is placed, and that nested map keys are written in key order.
- **CLI contract RFC**: the C3 table rows for `document create`, `document save`, `ticket create` and `ticket save`, and its "Unknown fields … are refused" sentence (`metadata` is the one open object); the C4 row for `comment add` (`:461`); "List ordering" (`:331`) for `--metadata`; the command taxonomy rows for `document list` and the ticket list verbs; "JSON v1 and human output" for the `Metadata:` lines.
- **Ticket relationships RFC**, "Queries" (`:232`): ready, blocked and plan also take `--metadata`.
- **Skills** (`skills/`, mirrored by `.claude/skills/` as the release process does): `manyhands-tickets` and `manyhands-documents` (create and save tables and an example), `manyhands-comments` (add table), `manyhands-finding-work` (the list filters, "`document list` has no filters", the `show` output) and `manyhands-overview/references/cli-conventions.md` ("Unknown fields are rejected"). The plan decides how the skills mark what needs the next release.

## Verification

The static gates across the tree; the fast tier; and, because `src/repository/mutation/` and the comment write change, the SSH targets `mutation_remote` and `comment_publication`, once at review-ready (AGENTS.md).

## Risks

- **Replay across the upgrade** (R-2): the pinned digest test guards it.
- **Build-dependent map order**: `preserve_order` differs between the desktop and CLI builds; sorting at conversion and in the digest text removes the difference (R-3, R-5).
- **Literal churn**: about 37 test literals change mechanically (E-2, E-3), which is noisy to review; the plan keeps them in one commit of their own.
- **The comment write path** sits under comment publication, whose recovery is subtle; the change there is one comparison and one parameter, and its SSH target runs at review-ready.

## Known limits

- A hand-written file's known keys still move after its unknown keys on its first save (fact 3); unchanged.
- The JSON answer of a refused key does not name it (R-8).
- The filter cannot name a key holding `=` that was written by hand (R-6).
- Comments have no human show, so their metadata shows only in `comment list --json`.

## Left to the builder

- The names of the patch, match and options types, and whether the patch type lives in `canonical` or `repository`.
- How the CLI maps a check failure to an input error, as long as human stderr names the key.
- The exact wording of the help summary and of the human error.

## Review record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | vh-j39te already covered the library and CLI | Decision | Owner: new ticket; vh-j39te narrowed and depends on it (decision 7) | vh-j39te `14161bac` |
| Planning research | Comments bring in the retry path and an SSH target | Decision | Owner kept comments (decision 8) | Facts 6, 20 |
| Planning research | Refusals cannot be named in JSON without a new contract | Ruling | R-8; the owner was told | Fact 12 |
| Planning research | A digest field added unconditionally breaks replay of 0.2.2 requests | Ruling | R-2 | Fact 10 |
