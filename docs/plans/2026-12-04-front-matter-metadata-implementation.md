---
id: 01M90N5HABGPG2FMXQ5XA9T1Z9
title: 'Implementation Plan: Project-Defined Front-Matter Fields'
manyhands_managed: true
manyhands_kind: document
---
# Implementation Plan: Project-Defined Front-Matter Fields

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `ticket create`, `ticket save`, `document create`, `document save` and `comment add` take a `metadata` patch of project-defined front-matter keys, in the library and the CLI; lists filter by those keys and human `show` prints them.

**Architecture:** One library module, `canonical::metadata`, owns the patch type, the owned-key table, the check, the JSON-to-YAML conversion, `apply` and the digest text. The mutation inputs and their bindings carry the patch as a field of their own; the domain receives it through `TicketWriteOptions`, a new `DocumentWriteOptions` and a crate-internal comment parameter. Reads gain a metadata match on `TicketFilter` and a document list that takes matches; the CLI adds the input member, a repeatable `--metadata` option and `Metadata:` lines.

**Tech Stack:** Rust, serde_yaml 0.9.34, serde_json, clap 4.6.7, git2, the CLI's own input parser (`src/bin/manyhands-cli/input.rs`).

**Status:** **draft**, not yet reviewed or approved.

**Spec:** `docs/plans/2026-12-04-front-matter-metadata-design.md` (managed document `01M90FST78CE4J2MCZDAH36FC2`, approved 2026-12-04 at `fd9dfb5e`; decisions 1–13, rulings R-1–R-20, "Required outcomes", named edits E-1–E-7). Ticket vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`) and its planning comments `01M90EKTH7NW4XFM4JBK88VBHD` and `01M90J4HQGRSC0ACGQYQ4RFHFX`.

## Owner questions (answered with the plan's approval)

1. **Approve the named edits E-1–E-7** of the design, with the sites Task 0 lists (recommended: yes).
2. **Other test edits**: may an edit to a pre-existing test that keeps every assertion's intent be applied and logged as E-n in the ledger, while one that removes or weakens an assertion still stops for the owner, as on vh-c97se? And are extra tests the plan does not list fine? (Recommended: yes to both.)
3. **Execution**: subagent-driven, implementers on Sonnet 5.5 at high effort, task reviews by risk and the final whole-branch review on the most capable model (recommended, as on vh-c97se).

## Global Constraints

- All work happens in the ticket worktree `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M90D98FFCP5BR6S9QRAFWG80`, on branch `manyhands/ticket/01M90D98FFCP5BR6S9QRAFWG80`. Merge `origin/main` into it when main moves; never rebase.
- Run Rust only as `devenv shell -- cargo <cmd>` with `CARGO_TARGET_DIR=/home/vhodges/work/src/manyhands/target/4wqvr`, so this branch never replaces the main checkout's `target/debug/manyhands-cli` and no `target/` appears in the worktree. At most one full build at a time across all agents; never copy a target directory.
- Ticket operations (status saves, comments, syncs, close) run from the main checkout as `devenv shell -- cargo run -q --locked --bin manyhands-cli -- …` against `--repo /home/vhodges/work/src/manyhands`, never with this branch's binary. Save every request ID in the ledger.
- Between steps run only the tests a step wrote or changed, by exact name: `--lib <path>::<test> -- --exact`, `--bin manyhands-cli <path>::<test> -- --exact`, or `--test <target> <name> -- --exact`. Never a whole SSH target between steps. If one test command runs past about 15 minutes, stop, narrow it, and note it in the ledger.
- The static gates, the fast tier and the SSH targets `mutation_remote`, `comment_publication` and `cli_remote` run once, in Task 10. Run the fast tier with `--no-fail-fast`; the three desktop scheduler tests known to fail under load are rerun alone by exact name.
- Tests at the cheapest layer: library unit tests, table-driven, by default; non-SSH integration targets for the mutation layer and the CLI; no new SSH case (design, Tests 3). No real waits.
- Named edits only (design E-1–E-7, and Owner question 2's answer). A pre-existing test that breaks outside them stops the work: record it in the ledger and ask the owner.
- No change to the JSON read output, result codes, recovery actions or any golden under `tests/fixtures/` except the help goldens of E-4 and the five example inputs of R-17.
- Desktop code changes only where a constructor needs the empty patch. After any task that touches `src/desktop/`, also run `check` and `clippy` with `--features desktop` alone.
- Manyhands content (tickets, comments, documents, RFCs, skills) is one line per paragraph, no hard wrap.
- Commit messages end with a `Co-Authored-By:` line naming the executing model, `<noreply@anthropic.com>`. Publish the ticket branch after each task with `item sync`, or with that task's `comment add`.

## Review Focus

- **Strings YAML would read as another type** (`"06"`, `"true"`, `"null"`, `"~"`, `""`, `"1e3"`, `"2026-12-04"`) must read back as the same strings, or a project's `wave: "06"` turns into a number: Task 1, `values_read_back_as_written`.
- **A hand edit of a key between `show` and `save`** must answer `external_change`, not silently overwrite or report `already_applied`: Task 3, `a_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change`.
- **A value holding C1 controls** (U+009B) must not reach the terminal raw from human `show`: Task 8, `item_show_prints_metadata_lines_escaped`.
- **One key holding a number in one ticket and a string in another** (`wave: 6`, `wave: '06'`): `--metadata wave=6` must match only the first and `wave=06` only the second: Task 7, `metadata_matches_by_text`.
- **A comment with metadata whose add is retried** must be checkpointed once and proved, not left unpublishable: Task 5, `a_comment_with_metadata_retried_after_its_write_is_checkpointed_once`.

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 1 | `src/canonical.rs`, create `src/canonical/metadata.rs`, `src/canonical/metadata_tests.rs`; `src/repository/discovery.rs` (depth constant) | — |
| 2 | `src/repository.rs`, `src/repository/mutation/bind/{ticket,document,comment}.rs`, `src/repository/comment_publication.rs`, `src/bin/manyhands-cli/{authoring,discussion}.rs`, `src/desktop/services/requests/build.rs`, create `src/repository/mutation/digest_compat_tests.rs`; E-3, E-7 sites | 1 |
| 3 | `src/repository.rs` (ticket create and edit), `bind/ticket.rs`; `tests/local_authoring.rs`, `tests/mutation_replay/{bindings,reenter,cache_loss}.rs`, `tests/mutation_relationships.rs` | 2 |
| 4 | `src/repository.rs` (document create and edit), `bind/document.rs`; `tests/local_authoring.rs`, `tests/mutation_replay/documents.rs`, `tests/mutation_replay/cache_loss.rs` | 2 |
| 5 | `src/repository.rs` (comment checkpoint), `src/repository/comment_publication.rs`, `bind/comment.rs`; `src/repository/comment_publication_tests.rs`, the `tests/mutation_replay` module that holds comment add replays | 2 |
| 6 | `src/bin/manyhands-cli/{input,authoring,discussion}.rs`, `schemas/input/v1/{ticket_create,ticket_save,document_create,document_save,comment_add}.schema.json`, `tests/fixtures/cli_input_v1/` (the same five), `tests/cli/{input_schemas,discussion,ticket_authoring,documents}.rs` | 3, 4, 5 |
| 7 | `src/repository/read/items.rs` (and its export beside `TicketFilter`); `src/repository/read/items_tests.rs`, `tests/read_items.rs`; E-2 sites | 1 |
| 8 | `src/bin/manyhands-cli/{catalog,parse,dispatch,human}.rs`, `catalog_tests.rs`, `human_tests.rs`; `tests/cli/content.rs`; E-4 goldens | 7 |
| 9 | `docs/RFC/{canonical-content-and-comment-schema,cli-contract,ticket-relationships-and-short-codes}.md`, `skills/` and `.agents/skills/` (six files each) | 6, 8 |
| 10 | — (gates, review, ticket) | all |

---

### Task 0: Preflight, ledger, start

**Files:**
- Create: `docs/plans/2026-12-04-front-matter-metadata-execution.md` on the ticket branch (execution ledger, no front matter: per task the base SHA, the tests run by name and their results, deviations, named edits applied, request IDs).

- [ ] **Step 1:** In the ticket worktree, `git fetch origin && git merge origin/main` (never rebase). Record the base SHA in the ledger.
- [ ] **Step 2:** Re-check every file, function, constant and line the design's facts and this plan cite (`grep -n`); record drift in the ledger and use the current names. Re-run the design's literal count (fact 24) and list every E-3 and E-7 site by file and line in the ledger.
- [ ] **Step 3:** From the main checkout, save the ticket's status as `in_progress` (ask the owner first if they use another word), commit the ledger on the ticket branch, and add the start comment: base SHA, the task list, and for each "Required outcomes" row the test that proves it. The comment publishes the branch.

### Task 1: The keys Manyhands owns and the metadata patch

**Files:**
- Modify: `src/canonical.rs` (add `pub mod metadata;`)
- Create: `src/canonical/metadata.rs`, `src/canonical/metadata_tests.rs` (`#[cfg(test)] #[path = "metadata_tests.rs"] mod tests;`)
- Modify: `src/repository/discovery.rs:328` (`MAX_UNKNOWN_METADATA_DEPTH` becomes `canonical::metadata::MAX_METADATA_DEPTH`)

**Interfaces:**
- Produces, in `canonical::metadata`:

```rust
pub const MAX_METADATA_DEPTH: usize = 64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataKind { Document, Ticket, Comment }
/// `Create` is a ticket or document create and a comment add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataVerb { Create, Save }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataChange { Set(serde_json::Value), Remove }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetadataPatch { pub entries: Vec<(String, MetadataChange)> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataRefusal { InvalidKey, OwnedKey, RepeatedKey, RemoveOnCreate, TooDeep, DoesNotReadBack }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataProblem { pub key: String, pub refusal: MetadataRefusal }
impl MetadataPatch {
    pub fn is_empty(&self) -> bool;
    /// Entries in order, the design's rules B.1–B.6 per entry; the first failure.
    pub fn check(&self, kind: MetadataKind, verb: MetadataVerb) -> Result<(), MetadataProblem>;
    /// Applies a checked patch (design B, "Apply"); R-19 for equal values.
    pub fn apply(&self, unknown: &mut serde_yaml::Mapping);
    /// `[[key, value-or-null], …]`, entry order, nested map keys in byte order, no white space.
    pub fn digest_text(&self) -> String;
}
/// Table A, with the `manyhands_` prefix.
pub fn is_owned_key(kind: MetadataKind, key: &str) -> bool;
/// Table A's named keys only (no prefix rule): keys `unknown_metadata` never holds. For filters (R-10).
pub fn is_never_unknown(kind: MetadataKind, key: &str) -> bool;
```

- [ ] **Step 1: Write the failing tests** in `src/canonical/metadata_tests.rs`:
  - `owned_keys_are_the_ones_the_parser_takes_out`: for each kind, build a canonical file holding each named key of table A with a valid value plus `extra: 1`, parse it with `canonical::parse_item`, and assert every named key except `slug`, `parent`, `deps` and `author` is absent from `unknown` while `extra` is present; assert `is_owned_key(kind, "manyhands_x")` and `!is_never_unknown(kind, "manyhands_x")`; assert `is_owned_key(Comment, "author")` and `is_owned_key(Document, "status") == false`.
  - `a_patch_is_refused_at_its_first_bad_entry`: one table row per refusal, each asserting `check(..) == Err(MetadataProblem { key, refusal })`: `""` and `"a\u{7}b"` and `"a=b"` → `InvalidKey`; ticket `"status"`, document `"title"`, comment `"author"`, any kind `"manyhands_x"` → `OwnedKey`; a key twice → `RepeatedKey`; `Remove` with `Create` → `RemoveOnCreate`; a list nested 65 deep → `TooDeep` and 64 deep → `Ok`; and a patch `[("good", Set(1)), ("", Set(1))]` reports key `""`.
  - `values_read_back_as_written`: for each of `"06"`, `"true"`, `"null"`, `"~"`, `""`, `"1e3"`, `"2026-12-04"`, `"a\nb"`, `"\u{0}"`, `3`, `-2`, `u64::MAX`, `1.0`, `2.5`, `-0.0`, `true`, `[1, "x", null]`, `{"b": 1, "a": {"d": 2, "c": 3}}`: apply `Set` to an empty mapping, `serialize_item` a document holding it, `parse_item` it back, and assert the parsed `unknown` equals the applied mapping and the nested map keys are in byte order; assert `1.0` reads back as a float and `3` as an integer.
  - `apply_keeps_places_and_appends_new_keys`: start from a parsed ticket whose file holds `wave: '02'`, `x: 1`, `cycle: C1`, `nested: {b: 1, a: 2}`; apply `[("wave", Set("03")), ("x", Remove), ("priority", Set("high")), ("nested", Set({"a": 2, "b": 1}))]`; assert the serialized front matter starts, in order, `cycle`, `nested` with `b` before `a` (R-19), `wave` in its old place relative to `cycle` per `shift_remove`, then `priority`, then `id`; and that removing an absent key changes nothing.
  - `the_digest_text_is_canonical`: two patches whose nested maps differ only in key order give equal `digest_text`; `Remove` is `null`; an empty patch gives `"[]"`.
- [ ] **Step 2:** Run `devenv shell -- cargo test --all-features --locked --lib canonical::metadata::tests` → FAIL (module missing).
- [ ] **Step 3:** Implement the module. Conversion: `is_i64`/`is_u64` numbers become YAML integers, other numbers floats; maps are built in byte order of their keys. `check` rule 6 writes `{key: value}` as YAML and parses it back.
- [ ] **Step 4:** Run the same command → PASS. Run `devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings`.
- [ ] **Step 5:** Commit `feat: canonical metadata patch and owned keys`; publish.

### Task 2: Carry an empty patch everywhere, and pin today's digests

**Files:**
- Create: `src/repository/mutation/digest_compat_tests.rs` (declared in `src/repository/mutation/mod.rs` under `#[cfg(test)]`)
- Modify: `src/repository.rs` (`TicketWriteOptions.metadata`; `DocumentWriteOptions`; `save_document_with`), `src/repository/mutation/bind/{ticket,document,comment}.rs`, `src/repository/comment_publication.rs`, `src/bin/manyhands-cli/{authoring,discussion}.rs`, `src/desktop/services/requests/build.rs`, and every E-3 and E-7 site listed in the ledger.

**Interfaces:**
- Consumes: `MetadataPatch`, `MetadataPatch::is_empty`, `MetadataPatch::digest_text` (Task 1).
- Produces:
  - `pub metadata: MetadataPatch` on `TicketCreateInput`, `TicketSaveInput`, `DocumentCreateInput`, `DocumentSaveInput`, `CommentAddInput`, and on `TicketWriteOptions` (default empty).
  - `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct DocumentWriteOptions { pub metadata: MetadataPatch }` and `pub fn save_document_with(&self, request: SaveDocumentRequest, options: DocumentWriteOptions) -> …` (same return type as `save_document`, which now calls it with the default).
  - A `metadata: MetadataPatch` field in `TicketBinding`, `DocumentBinding` (empty for a move) and `CommentAddBinding`, set in `From<…Input>`.
  - `pub(crate) fn submit_comment_with_metadata(&self, request, metadata: &MetadataPatch, author, restart, release_unwritten, synchronize)`; `submit_comment_with` keeps its signature and calls it with an empty patch. `publish_comment_with_config` and `checkpoint_comment_locally_with` take `metadata: &MetadataPatch` (an `#[allow(clippy::too_many_arguments)]` is acceptable).

- [ ] **Step 1: Write the characterization test** `requests_without_metadata_digest_as_before` in `digest_compat_tests.rs`: one fixed input of each of the five commands (fixed root, IDs, draft, observation, `parent`, `deps`, comment body), each bound and digested the way `reply.rs:45-52` does with a fixed request ID and scope key; assert each `finish()` equals a hex literal.
- [ ] **Step 2:** Run it on the unchanged code to read the five values, paste them in, run again → PASS. Commit `test: pin request digests without metadata` before any other change.
- [ ] **Step 3:** Add the fields and parameters above with empty values at every constructor; each binding's `fields` names `metadata` and adds `.field("metadata", FieldValue::Text(&text))` after its existing fields only when `!metadata.is_empty()`. The domain receives the patch but nothing applies it yet. Apply E-3 and E-7 (add the empty patch, nothing else).
- [ ] **Step 4:** Run `devenv shell -- cargo check --all-targets --all-features --locked`, `devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings`, `--features desktop` check and clippy alone, and `--lib repository::mutation::digest_compat_tests::requests_without_metadata_digest_as_before -- --exact` → PASS.
- [ ] **Step 5:** Commit `refactor: carry an empty metadata patch through the writes` (the E-3 and E-7 edits in this one commit); publish.

### Task 3: Ticket writes

**Files:**
- Modify: `src/repository.rs` (ticket create ~:3404 and edit ~:3442: apply `options.metadata` after `apply_ticket_write_options`), `src/repository/mutation/bind/ticket.rs` (`validate`, `holds`, the options passed to the domain)
- Test: `tests/local_authoring.rs`, `tests/mutation_relationships.rs`, `tests/mutation_replay/{bindings,reenter,cache_loss}.rs`

**Interfaces:**
- Consumes: `TicketWriteOptions.metadata`, `TicketBinding.metadata` (Task 2); `check`, `apply` (Task 1).

- [ ] **Step 1: Write the failing tests:**
  - `tests/local_authoring.rs` `ticket_metadata_patch_sets_changes_and_removes_keys_in_place`: a ticket file with `wave`, `x`, `cycle` and a body; `save_ticket_with` whose options set `wave`, remove `x`, add `priority`; assert the file's exact front matter (unknown keys in order `wave`, `cycle`, `priority`, then the known keys) and the body unchanged.
  - `tests/mutation_relationships.rs` `a_create_with_deps_parent_and_metadata_retried_after_its_write_writes_once`: a create with `deps`, `parent` and a patch, stopped at `FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence`, retried with the same request: `ok`, one checkpoint, front matter `slug`, `parent`, `deps`, then the patch's keys.
  - `tests/mutation_replay/reenter.rs` `a_retry_completes_a_metadata_save_that_stopped_after_its_write`: as `a_retry_finishes_a_request_that_stopped_after_its_write`, with a patch; the retry finishes with one checkpoint that holds the patch.
  - `tests/mutation_replay/bindings.rs`: `the_same_request_with_another_metadata_patch_is_a_mismatch` (`request_mismatch`, nothing written); `a_metadata_patch_that_changes_nothing_is_already_applied`; `a_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it`; `a_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change`; `a_refused_metadata_patch_writes_nothing` (`invalid_input` for an owned key and for a `Remove` in a create).
  - `tests/mutation_replay/cache_loss.rs` `a_ticket_create_with_metadata_retried_after_the_cache_is_lost`: the same patch → `already_applied`; another patch → `occupied_path`.
- [ ] **Step 2:** Run each by exact name (`--test local_authoring <name> -- --exact`, `--test mutation_relationships …`, `--test mutation_replay …`) → FAIL.
- [ ] **Step 3:** Implement: the domain applies the patch after the relationship options in create and edit; the binding passes its patch in the options it gives the domain (after `prepare` or re-entry set the relationship options); `holds` applies the patch after the options; `validate` runs `check(MetadataKind::Ticket, verb)` and probes with the patch applied to an empty mapping.
- [ ] **Step 4:** Run the same tests → PASS; rerun the Task 2 characterization test → PASS; clippy.
- [ ] **Step 5:** Commit `feat: ticket create and save take metadata`; publish.

### Task 4: Document writes

**Files:**
- Modify: `src/repository.rs` (document create ~:2960 and edit ~:3017 apply `options.metadata`), `src/repository/mutation/bind/document.rs` (`validate`, `holds`, `call_domain` uses `save_document_with`)
- Test: `tests/local_authoring.rs`, `tests/mutation_replay/{documents,cache_loss}.rs`

**Interfaces:**
- Consumes: `DocumentWriteOptions`, `save_document_with`, `DocumentBinding.metadata` (Task 2).

- [ ] **Step 1: Write the failing tests:**
  - `tests/local_authoring.rs` `document_metadata_patch_sets_changes_and_removes_keys_in_place` (as Task 3's, for a document with `date`, `author`, `status`), and `document_create_writes_its_metadata`.
  - `tests/mutation_replay/documents.rs`: `a_document_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it`; `…_is_an_external_change_when_another_writer_changed_the_key`; `a_document_metadata_patch_that_changes_nothing_on_a_non_canonical_file_rewrites_it` (`ok`, the canonical bytes committed: the qualified row of "Required outcomes"); `a_document_move_keeps_every_extra_key_in_place`; `a_retry_completes_a_document_metadata_save_that_stopped_after_its_write`.
  - `tests/mutation_replay/cache_loss.rs` `a_document_create_with_metadata_retried_after_the_cache_is_lost` (same patch `already_applied`, another `occupied_path`).
- [ ] **Step 2:** Run each by exact name → FAIL.
- [ ] **Step 3:** Implement the domain apply and the binding: a create `holds` when `unknown` equals the patch applied to an empty mapping; a save `holds` when applying the patch to the file's `unknown` changes nothing; a move does not compare it; `validate` checks with `MetadataKind::Document`.
- [ ] **Step 4:** Run the same tests and the characterization test → PASS; clippy.
- [ ] **Step 5:** Commit `feat: document create and save take metadata`; publish.

### Task 5: Comment writes and the receipt proof

**Files:**
- Modify: `src/repository.rs` (`checkpoint_comment_locally_with`: new comment `unknown` ~:3876; retry comparison ~:3848; the receipt proof call ~:4043), `src/repository/comment_publication.rs` (`checkpoint_comment` drops the clause at ~:932; `prove_comment_receipt` takes the intended `unknown` beside the body), `src/repository/mutation/bind/comment.rs` (`prepare` runs the check)
- Test: `src/repository/comment_publication_tests.rs`; the `tests/mutation_replay` module that holds comment add replays (`grep -ln CommentAddInput tests/mutation_replay`)

**Interfaces:**
- Consumes: `submit_comment_with_metadata`, the `metadata` parameters (Task 2).
- Produces: `prove_comment_receipt(&self, root, binding, request: Option<(&str, &serde_yaml::Mapping)>)`, the body and the intended `unknown` together; callers with a request pass both, `operation resume` passes `None`.

- [ ] **Step 1: Write the failing tests:**
  - `comment_publication_tests.rs` `checkpoint_comment_accepts_extra_keys_and_still_pins_the_commit`: a checkpoint commit whose comment has `reviewed: true` is accepted; one with a wrong message, a wrong parent, or two added files is refused.
  - `comment_publication_tests.rs` `a_receipt_with_a_request_compares_the_extra_keys`: with a request whose patch is `{reviewed: true}`, a checkpoint holding `reviewed: false` is `OccupiedItemPath`, one holding `reviewed: true` is proved; with `None`, both are proved.
  - In the replay module: `a_comment_with_metadata_is_checkpointed_and_proved` (no publication remote: `ok`, publication pending, the file's `unknown` is the patch); `a_comment_with_metadata_retried_after_its_write_is_checkpointed_once` (stopped at `BeforeCheckpointCommit`, retried: one checkpoint); `a_comment_retry_that_finds_other_extra_keys_is_occupied` (stopped at `BeforeCheckpointCommit`, the file's key edited, retried: `occupied_path`); `a_comment_metadata_patch_with_an_owned_key_is_refused` (`author` → `invalid_input`, nothing written).
- [ ] **Step 2:** Run each by exact name → FAIL.
- [ ] **Step 3:** Implement as the design's C "Comments" and R-20 say.
- [ ] **Step 4:** Run the same tests and the characterization test → PASS; clippy.
- [ ] **Step 5:** Commit `feat: comment add takes metadata`; publish with a **ticket checkpoint comment**: Tasks 1–5 done, tests run by name, named edits applied.

### Task 6: CLI input

**Files:**
- Modify: `src/bin/manyhands-cli/input.rs` (an accessor for an optional object member), `src/bin/manyhands-cli/authoring.rs` (four verbs: `only` lists and inputs), `src/bin/manyhands-cli/discussion.rs` (`comment add`), the five input schemas, the five example inputs
- Test: `tests/cli/input_schemas.rs` (E-1), `tests/cli/discussion.rs` (E-6), `tests/cli/ticket_authoring.rs`, `tests/cli/documents.rs`, `src/bin/manyhands-cli/input_tests.rs`

**Interfaces:**
- Consumes: `MetadataPatch::check` (Task 1); the `metadata` input fields (Task 2).
- Produces: `InputObject::metadata(&self, kind: MetadataKind, verb: MetadataVerb) -> Result<MetadataPatch, InputError>` (absent → empty; a non-object or `null` → `WrongType { field: "metadata", expected: "an object" }`; a failed check → a new `InputError::Metadata { key: String, reason: &'static str }` whose detail names `metadata.<key>` through `render::field`).

- [ ] **Step 1: Write the failing tests:**
  - `input_tests.rs` `metadata_members_become_a_patch_in_key_order`: `{"metadata": {"b": 1, "a": null}}` gives entries `a` → `Remove`, `b` → `Set(1)` for `Save`; the same for `Create` is the `RemoveOnCreate` error naming `a`; `{}` and an absent member give an empty patch; `"metadata": null` and `"metadata": [1]` give `WrongType`.
  - `tests/cli/ticket_authoring.rs` `metadata_sets_and_removes_keys_and_refusals_name_the_key_in_human_output_only`: a real-process `ticket create` with `metadata`, `ticket save` removing one key and setting another, `ticket show --json` reading them back in `unknown_metadata`; a save with `"metadata": {"status": "x"}` exits 2, `invalid_input`, human stderr contains `metadata.status`, the JSON envelope carries no detail, nothing written; a save with only `metadata` on a closed ticket answers `ticket_closed`.
  - `tests/cli/documents.rs` `document_metadata_round_trips_through_create_save_and_show` (with a key holding U+009B escaped in the human error).
  - E-1 in `tests/cli/input_schemas.rs` and E-6 in `tests/cli/discussion.rs`.
- [ ] **Step 2:** Run each by exact name (`--test cli <name> -- --exact`, `--bin manyhands-cli <path>::<name> -- --exact`) → FAIL.
- [ ] **Step 3:** Implement: each of the five verbs adds `"metadata"` to its `only` list and reads it with `InputObject::metadata` while reading the input, before any fill read; `fill::needs_read_*` ignore it. Each schema gains `"metadata": {"type": "object"}`; each example gains `"metadata": {"wave": "06"}` (the comment example `{"reviewed": true}`).
- [ ] **Step 4:** Run the same tests, and `every_input_schema_uses_only_the_checked_keywords_and_is_closed`, `every_example_input_validates_against_its_schema`, `skill_json_examples_match_their_input_schema`, `every_c3_example_input_runs` (`tests/cli/authoring_exits.rs`) and `the_example_input_runs_through_the_binary` (`tests/cli/discussion.rs`) by exact name → PASS.
- [ ] **Step 5:** Commit `feat(cli): metadata input on create, save and comment add`; publish.

### Task 7: Library filter

**Files:**
- Modify: `src/repository/read/items.rs` (`TicketFilter`, `matches`, `list_items`, a new document list), the module that re-exports `TicketFilter`
- Test: `src/repository/read/items_tests.rs`, `tests/read_items.rs`; E-2 sites

**Interfaces:**
- Produces:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataMatch { pub key: String, pub value: Option<String> }
// TicketFilter gains: pub metadata: Vec<MetadataMatch>   (default empty)
pub fn list_documents_matching(&self, repo: &ResolvedRepository, metadata: &[MetadataMatch]) -> Result<ItemListDto, ReadError>;
pub(super) fn metadata_holds(values: &serde_json::Map<String, serde_json::Value>, matches: &[MetadataMatch]) -> bool;
```

- [ ] **Step 1: Write the failing tests:**
  - `items_tests.rs` `metadata_matches_by_text`: one table over `metadata_holds`: string equal / not equal; number `6` matches `"6"` not `"06"`; string `"06"` matches `"06"` not `"6"`; `true` matches `"true"`; a list matches an element; a nested list and a map never match a value; `null` matches presence only; a missing key matches nothing; two matches must both hold.
  - `tests/read_items.rs` `lists_filter_by_metadata`: tickets and documents with metadata; `list_tickets` with a metadata filter, `ticket_readiness` with one, and `list_documents_matching` return only the matching items; a nonconforming entry is still listed.
  - E-2 at its two sites.
- [ ] **Step 2:** Run each by exact name → FAIL.
- [ ] **Step 3:** Implement `metadata_holds` (design E, "Filter"); `TicketFilter::matches` also requires it; `list_items` applies it to documents; `list_documents` is unchanged and `list_documents_matching` passes the matches.
- [ ] **Step 4:** Run the same tests → PASS; clippy, and `--features desktop` check and clippy alone (desktop `TicketFilter` literals use `..`).
- [ ] **Step 5:** Commit `feat: filter lists by metadata`; publish.

### Task 8: CLI filter and human show

**Files:**
- Modify: `src/bin/manyhands-cli/catalog.rs` (a `METADATA` option in `FILTER`, `TICKET_LIST` and `document list`), `src/bin/manyhands-cli/parse.rs` (`ArgAction::Append` for `metadata` in `verb_command`; usage errors in `validate`), `src/bin/manyhands-cli/dispatch.rs` (`ticket_filter` and `document_list` read the matches), `src/bin/manyhands-cli/human.rs` (`item_show`)
- Test: `src/bin/manyhands-cli/catalog_tests.rs` (E-5), `src/bin/manyhands-cli/human_tests.rs`, `src/bin/manyhands-cli/dispatch_tests.rs`, `tests/cli/content.rs`; E-4 goldens

**Interfaces:**
- Consumes: `MetadataMatch`, `TicketFilter.metadata`, `list_documents_matching` (Task 7); `is_never_unknown` (Task 1).
- The option: `option("--metadata", Some("key[=value]"), false, "Filter by an extra front-matter field; repeatable; all must match.")`.

- [ ] **Step 1: Write the failing tests:**
  - `human_tests.rs` `item_show_prints_metadata_lines_escaped`: an `ItemDto` whose `unknown_metadata` is `{"b": [1, "x"], "a": "\u{9b}31m"}` prints `Metadata: a = …` then `Metadata: b = [1,"x"]` right after `Team:`, and the output holds no Cc character.
  - `dispatch_tests.rs` `metadata_options_become_matches`: `ticket list --metadata wave=06 --metadata reviewed` gives two matches, the second a presence match, and a value holding `=` keeps it (`a=b=c` → key `a`, value `b=c`).
  - `tests/cli/content.rs` `lists_filter_by_metadata_and_refuse_keys_they_never_hold`: real-process `ticket list`, `ticket ready`, `ticket plan` and `document list` with repeated `--metadata`; `ticket list --metadata status=open`, `document list --metadata title=x` and `--metadata =x` exit 2 with `usage_error`; `ticket list --metadata manyhands_x=1` is accepted.
  - E-4 (regenerate the three help goldens and diff them: only `--metadata` entries added) and E-5.
- [ ] **Step 2:** Run each by exact name → FAIL.
- [ ] **Step 3:** Implement as the design's E says.
- [ ] **Step 4:** Run the same tests and `tests/cli/help.rs`'s golden tests, `inventory.rs`'s catalog tests and `skill_commands_are_catalogued` by exact name → PASS.
- [ ] **Step 5:** Commit `feat(cli): --metadata filter and metadata lines in show`; publish with a **ticket checkpoint comment**: Tasks 6–8 done, tests run by name, named edits applied.

### Task 9: RFCs and skills

**Files:**
- Modify: `docs/RFC/canonical-content-and-comment-schema.md`, `docs/RFC/cli-contract.md`, `docs/RFC/ticket-relationships-and-short-codes.md`; in both `skills/` and `.agents/skills/`: `manyhands-tickets/SKILL.md`, `manyhands-documents/SKILL.md`, `manyhands-comments/SKILL.md`, `manyhands-finding-work/SKILL.md`, `manyhands-overview/references/cli-conventions.md`, `manyhands-overview/references/errors-and-exit-codes.md`

- [ ] **Step 1:** Write each amendment the design's "Document amendments" lists, dated 2026-12-04 and naming vh-4wqvr, at the lines it cites; taxonomy and CLI-table rows put `--metadata` in the second column.
- [ ] **Step 2:** Update the skills per R-18: the create, save and add tables gain `metadata` with an example in a `json schema=…` block; "send only the keys you change"; the list filters; the `show` lines; each marked "on a build with front-matter metadata (vh-4wqvr)", with what 0.2.2 answers instead. The `Minimum CLI version` line stays. Make the same edit in both trees.
- [ ] **Step 3:** Run `--test cli` tests `skill_json_examples_match_their_input_schema`, `skill_commands_are_catalogued` and the RFC inventory tests (`tests/cli/inventory.rs`) by exact name → PASS.
- [ ] **Step 4:** Commit `docs: front-matter metadata in the RFCs and skills`; publish.

### Task 10: Review-ready and close

- [ ] **Step 1:** `git fetch origin`; if main moved, `git merge origin/main`; `git merge-tree --write-tree HEAD origin/main` is clean.
- [ ] **Step 2: Static gates:** `devenv shell -- cargo check --all-features --locked`; `devenv shell -- cargo fmt --check`; `devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings` → clean.
- [ ] **Step 3: Fast tier** exactly as AGENTS.md lists it, with `--no-fail-fast` → PASS (the three known scheduler flakes rerun alone by exact name).
- [ ] **Step 4: SSH targets**, each as `devenv shell -- cargo test --all-features --locked --test <target>`: `mutation_remote`, `comment_publication`, `cli_remote` → PASS. Record times.
- [ ] **Step 5:** A fresh whole-branch reviewer on the most capable model, against the design and this plan; fix and re-review the fixes.
- [ ] **Step 6:** From the main checkout, save the status `review_ready` (ask the owner first if they use another word); add the review-ready comment: gates, tiers, review result, named edits applied, and the merge notes (no registry migration; the skills' minimum version is raised at the next release; native CI after merge on the owner's dispatch).
- [ ] **Step 7:** After the owner's approval: ask which status the ticket ends with and save it; check `git -C <worktree> status --short --ignored` and the nested-repository `find` (tickets skill); `ticket close --prepare`, show the preview and wait; confirm only after the owner's OK, with the key loaded in ssh-agent. Promote the design and this plan with the owner's go-ahead, each with `document promote` (show then wait). Delete `target/4wqvr` afterwards.

## Plan Self-Review

| Design item | Task |
| --- | --- |
| Decisions 1, 4, 11; A; B "Check" | 1 (table), 6 (CLI), 3–5 (bindings) |
| Decision 2; B "Conversion"; R-5, R-7 | 1 |
| Decision 3; B "Apply"; R-4, R-19 | 1, 3, 4, 5 |
| Decision 5 (show, lists), 6; E; R-10, R-11, R-15 | 7, 8 |
| Decision 5 (comments), 8, 10; C "Comments"; R-13, R-20 | 5 |
| Decision 7, R-1, R-14 (desktop untouched) | 2 |
| Decision 12; D | 6 |
| C "Bindings"; facts 8, 9 | 2, 3, 4, 5 |
| C "Digests"; R-2, R-3 | 1, 2 (characterization), 3–5 |
| C "Tickets"; fact 4; the ticket rows of "Required outcomes" | 3 |
| C "Documents"; R-12; the document rows | 4 |
| D; R-9, R-17; E-1, E-6 | 6 |
| R-16 (send only what you change) | 9 |
| R-18; Document amendments | 9 |
| E-2 | 7 |
| E-3, E-7 | 2 |
| E-4, E-5 | 8 |
| Non-goal: closed tickets answer `ticket_closed` | 6 |
| Verification | 10 |
