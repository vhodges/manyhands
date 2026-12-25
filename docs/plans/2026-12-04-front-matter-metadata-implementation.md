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

**Status:** **implemented**, 2026-12-04 (vh-4wqvr's review approved by the owner). Approved by the owner, 2026-12-04, after review rounds 1 and 2 (round 2's edits not independently reviewed), with every owner question answered as recommended ("All approved. implementation is approved, subagent driven"). Implementation is authorized; execution is subagent-driven. Two test descriptions use `component` where they said `priority`, at the owner's note during implementation that `priority` is becoming a standard ticket field.

**Spec:** `docs/plans/2026-12-04-front-matter-metadata-design.md`, managed document `01M90FST78CE4J2MCZDAH36FC2`, approved 2026-12-04 at `fd9dfb5e` (decisions 1–13, rulings R-1–R-20, "Required outcomes", named edits E-1–E-7). Read it in its worktree, `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M90FST78CE4J2MCZDAH36FC2`, since it is not on main until promoted. This plan is managed document `01M90N5HABGPG2FMXQ5XA9T1Z9`, worktree `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M90N5HABGPG2FMXQ5XA9T1Z9`. Ticket vh-4wqvr (`01M90D98FFCP5BR6S9QRAFWG80`) and its planning comments `01M90EKTH7NW4XFM4JBK88VBHD` and `01M90J4HQGRSC0ACGQYQ4RFHFX`.

## Planning amendments to the design (for the owner's approval)

- **P-1. A library `Set` of a top-level JSON `null` is refused.** The design's type allows `MetadataChange::Set(Value::Null)` beside `Remove`, and its digest text writes both as `null`. Decision 2 says null removes, and the CLI maps a `null` member to `Remove`; a library caller who means to remove sends `Remove`. `check` refuses a top-level `Set(Null)` with a new refusal `NullSet`, so a create cannot write `key: null` and two different patches cannot share a digest. A `null` nested inside a list or map is a value, as the design says.
- **P-2. `--metadata key=` (an empty value) matches a key whose value is the empty string;** presence is `--metadata key` with no `=`. The design splits at the first `=`; this states the empty case.
- **P-3. Human `show` prints the metadata lines in the byte order of their keys,** sorting them itself rather than trusting the DTO map's order, which depends on `serde_json`'s `preserve_order` (design fact 26).

## Owner questions (answered 2026-12-04: all as recommended)

1. **Approve the named edits E-1–E-7 at the sites listed in "Named edit sites"** (recommended: yes).
2. **Other test edits:** an edit to a pre-existing test that keeps every assertion's intent is applied and logged as E-n in the ledger, while one that removes, weakens or reverses an assertion still stops for the owner; tests the plan does not list are fine (recommended: yes, as on vh-c97se).
3. **Execution:** subagent-driven, implementers on Sonnet 5.5 at high effort, task reviews by risk, the final whole-branch review on the most capable model (recommended, as on vh-c97se).
4. **Status words:** `in_progress` at Task 0 and `review_ready` at Task 10 (recommended).
5. **Approve P-1–P-3** (recommended: yes; the design is updated to match).

## Global Constraints

- **Roles.** Only the orchestrator writes the execution ledger, saves ticket status, adds ticket comments and publishes branches. Implementers commit their task on the ticket branch and report.
- All work happens in the ticket worktree `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M90D98FFCP5BR6S9QRAFWG80`, on branch `manyhands/ticket/01M90D98FFCP5BR6S9QRAFWG80`. Merge `origin/main` into it when main moves; never rebase.
- **Cargo.** Every cargo command in this plan runs as `CARGO_TARGET_DIR=/home/vhodges/work/src/manyhands/target/4wqvr devenv shell -- cargo …` (abbreviated below as `cargo …`), so this branch never replaces the main checkout's binaries and no `target/` appears in the worktree. At most one full build at a time across all agents; never copy a target directory.
- **Desktop.** After any task that touches `src/desktop/` or a type the desktop constructs, also run `cargo check --features desktop --locked --all-targets` and `cargo clippy --features desktop --locked --all-targets -- -D warnings`.
- Ticket operations (status saves, comments, syncs, close) run from the main checkout as `devenv shell -- cargo run -q --locked --bin manyhands-cli -- …` (its own default target dir) against `--repo /home/vhodges/work/src/manyhands`, never with this branch's binary. Save every request ID in the ledger.
- **Tests between steps:** only the tests a step wrote or changed, by exact name with their module path: `cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <module path>::<test> -- --exact`, or `--test <target> <module>::<test> -- --exact` (the `cli` and `mutation_replay` targets hold their tests in modules, e.g. `--test cli ticket_authoring::<test>`, `--test mutation_replay bindings::<test>`). **Every run must report at least one test run; a run of zero is a failed step.** Never a whole SSH target between steps. If one test command runs past about 15 minutes, stop, narrow it, and note it in the ledger.
- **"Regression guard"** marks a new test that already passes before its task's implementation, because it pins behaviour that must not change; its Step 2 expects PASS, not FAIL.
- The static gates, the fast tier and the SSH targets `mutation_remote`, `comment_publication` and `cli_remote` run once, in Task 10, and again only for what a later fix changes. Run the fast tier with `--no-fail-fast`; the three desktop scheduler tests known to fail under load (`desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention`, `desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt`, `desktop::services::scheduler::loop_tests::user_job_waits_for_retirement`) are rerun alone by exact name if they fail.
- **Shared test support.** E-3 edits `tests/support/mutation.rs`, which every target that uses `support` compiles, SSH targets included. The edits only add an empty patch to constructors, which `cargo check --all-targets` proves; no SSH target beyond the three above is selected for them. Record this in the ledger.
- Tests at the cheapest layer: library unit tests, table-driven, by default; non-SSH integration targets for the mutation layer and the CLI; no new SSH case (design, Tests 3). No real waits.
- Named edits only (E-1–E-7 at the sites below, and Owner question 2's answer). A pre-existing test that breaks outside them stops the work: record it in the ledger and ask the owner.
- No change to the JSON read output, result codes, recovery actions or any golden under `tests/fixtures/` except the help goldens of E-4 and the five example inputs of R-17.
- Manyhands content (tickets, comments, documents, RFCs, skills) is one line per paragraph, no hard wrap.
- Commit messages end with a `Co-Authored-By:` line naming the executing model, `<noreply@anthropic.com>`. The orchestrator publishes the ticket branch after each task with `item sync`, or with that task's `comment add`.

## Review Focus

- **Strings YAML would read as another type** (`"06"`, `"true"`, `"null"`, `"~"`, `""`, `"1e3"`, `"2026-12-04"`) must read back as the same strings, or a project's `wave: "06"` turns into a number: Task 1, `values_read_back_as_written`.
- **A hand edit of a key between `show` and `save`** must answer `external_change`, not silently overwrite or report `already_applied`: Task 3, `bindings::a_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change`.
- **A key or value holding C1 controls** (U+009B) must not reach the terminal raw from human `show`: Task 8, `content_show_escapes_metadata_but_preserves_requested_body_bytes` (extended).
- **One key holding a number in one ticket and a string in another** (`wave: 6`, `wave: '06'`): `--metadata wave=6` must match only the first and `wave=06` only the second: Task 7, `metadata_matches_by_text`.
- **A comment with metadata whose add is retried** must be checkpointed once and proved, not left unpublishable: Task 5, `comments::a_comment_with_metadata_retried_before_its_checkpoint_is_checkpointed_once`.

## Named edit sites

Each adds the empty value of the new field and changes nothing else.

- **E-2** (`metadata: Vec::new()`): `tests/cli/content.rs:443`, `tests/read_items.rs:1342`.
- **E-3** (`metadata: Default::default()`, so no file needs a new `use`):
  - `TicketWriteOptions`: `tests/mutation_relationships.rs:213`, `:245`, `:271`, `:294`, `:398`, `:463`.
  - `TicketCreateInput`: `src/desktop/test_support/fixtures.rs:326`; `src/repository/command_index_tests.rs:415`; `src/repository/comment_publication_tests.rs:2127`; `src/repository/index_step_tests.rs:256`; `src/repository/mutation/reenter_tests.rs:85`; `src/repository/mutation/setup_gate_tests.rs:101`; `src/repository/setup/test_world.rs:677`; `tests/mutation_confirmation.rs:1339`; `tests/mutation_confirmation/abandon.rs:2343`; `tests/mutation_remote.rs:1203`, `:5198`; `tests/repository_enablement.rs:4331`; `tests/repository_enablement/enablement_index.rs:38`; `tests/support/mutation.rs:388`.
  - `TicketSaveInput`: `src/desktop/services/drafts/save_tests.rs:419`; `src/desktop/test_support/drafts.rs:210`; `src/desktop/test_support/fixtures.rs:486`, `:832`; `src/desktop/view/item/edit_restored_tests.rs:103`; `src/desktop/view/item/edit_save_tests.rs:1029`; `src/repository/command_index_tests.rs:318`; `src/repository/index_step_tests.rs:239`; `src/repository/mutation/reenter_tests.rs:97`; `src/repository/mutation/setup_gate_tests.rs:126`; `src/repository/read/graph_tests.rs:1177`; `tests/drafts/targets.rs:252`; `tests/mutation_confirmation/abandon.rs:34`; `tests/mutation_replay/reenter.rs:968`; `tests/support/mutation.rs:371`.
  - `DocumentCreateInput`: `src/desktop/test_support/fixtures.rs:385`; `tests/mutation_replay/bindings.rs:81`; `tests/mutation_replay/documents.rs:619`; `tests/support/mutation.rs:760`.
  - `DocumentSaveInput`: `src/desktop/services/drafts/create_tests.rs:240`; `src/desktop/services/drafts/save_tests.rs:410`; `src/desktop/test_support/drafts.rs:158`, `:184`; `src/desktop/view/create_tests.rs:1383`; `src/desktop/view/lifecycle/privacy_promote_tests.rs:59`; `src/repository/command_index_tests.rs:1078`; `tests/drafts/targets.rs:471`; `tests/support/mutation.rs:769`.
  - `CommentAddInput`: `src/bin/manyhands-cli/collaboration_tests.rs:44`; `src/desktop/view/item/posting_tests/files.rs:142`; `src/repository/command_index_tests.rs:442`; `src/repository/comment_publication_tests.rs:2151`; `tests/mutation_bridges/context.rs:326`; `tests/mutation_remote.rs:4849`; `tests/mutation_remote/comment.rs:158`; `tests/mutation_remote/conflict_read.rs:1236`; `tests/mutation_remote/resolution.rs:1641`; `tests/mutation_remote/resume.rs:152`; `tests/mutation_replay/publication_wait.rs:50`, `:140`; `tests/mutation_replay/resume.rs:1228`.
- **E-7**: `src/repository/mutation/bind/comment_tests.rs:117` (`CommentAddBinding`).
- **E-1, E-4, E-5, E-6**: as the design states, in Tasks 6 and 8.

Lines are at main `54e47e5c`; Task 0 re-checks them.

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 1 | `src/canonical.rs`, create `src/canonical/metadata.rs`, `src/canonical/metadata_tests.rs`; `src/repository/discovery.rs` (depth constant) | — |
| 2 | `src/repository.rs`, `src/repository/mutation/{mod.rs,bind/ticket.rs,bind/document.rs,bind/comment.rs}`, `src/repository/comment_publication.rs`, `src/bin/manyhands-cli/{authoring,discussion}.rs`, `src/desktop/services/requests/build.rs`, create `src/repository/mutation/digest_compat_tests.rs`; E-3, E-7 sites | 1 |
| 3 | `src/repository.rs` (`apply_ticket_write_options`), `bind/ticket.rs`; `tests/local_authoring.rs`, `tests/mutation_relationships.rs`, `tests/mutation_replay/{bindings,reenter,cache_loss}.rs` | 2 |
| 4 | `src/repository.rs` (document create and edit), `bind/document.rs`; `tests/local_authoring.rs`, `tests/mutation_replay/{documents,cache_loss}.rs` | 2 |
| 5 | `src/repository.rs` (comment checkpoint), `src/repository/comment_publication.rs`, `bind/comment.rs`; `src/repository/comment_publication_tests.rs`, create `tests/mutation_replay/comments.rs` | 2 |
| 6 | `src/bin/manyhands-cli/{input,authoring,discussion}.rs`, the five input schemas and example inputs; `tests/cli/{input_schemas,discussion,ticket_authoring,documents}.rs`, `src/bin/manyhands-cli/input_tests.rs` | 3, 4, 5 |
| 7 | `src/repository/read/items.rs` (and its export beside `TicketFilter`), `src/bin/manyhands-cli/dispatch.rs:53`; `src/repository/read/items_tests.rs`, `tests/read_items.rs`; E-2 sites | 1 |
| 8 | `src/bin/manyhands-cli/{catalog,parse,dispatch,human}.rs`, `catalog_tests.rs`, `human_tests.rs`, `dispatch_tests.rs`; `tests/cli/content.rs`; E-4 goldens | 7 |
| 9 | `docs/RFC/{canonical-content-and-comment-schema,cli-contract,ticket-relationships-and-short-codes}.md`, `skills/` and `.agents/skills/` (six files each) | 6, 8 |
| 10 | — (gates, review, ticket) | all |

---

### Task 0: Preflight, ledger, start

**Files:**
- Create: `docs/plans/2026-12-04-front-matter-metadata-execution.md` on the ticket branch (execution ledger, no front matter: per task the base SHA, the tests run by name and how many ran, deviations, named edits applied, request IDs).

- [ ] **Step 1:** In the ticket worktree, `git fetch origin && git merge origin/main` (never rebase). Record the base SHA in the ledger.
- [ ] **Step 2:** Re-check every file, function, constant and line the design's facts and this plan cite (`grep -n`); record drift in the ledger and use the current names. Re-check every "Named edit sites" line. Then sweep for other tests this change could break, and list in the ledger what each finds: `grep -rn` over `src/` and `tests/` for `unknown.is_empty()`, `"Unknown input field"`, `additionalProperties`, `cli_input_v1`, `TicketFilter {`, `CommentAddBinding {`, `submit_comment_with(`, `prove_comment_receipt(`; the help goldens' option lists; and the RFC sentences the design amends ("nine closed input schemas", "two closed input schemas", "exactly one closed"). A pre-existing test outside the named edits that the change would break goes to the owner before Task 1.
- [ ] **Step 3:** Commit the ledger on the ticket branch. Then, from the main checkout, save the ticket's status `in_progress`, and add the start comment: base SHA, the task list, and the "Plan Self-Review" outcome table (each "Required outcomes" row and its test). The comment publishes the branch.

### Task 1: The keys Manyhands owns and the metadata patch

**Files:**
- Modify: `src/canonical.rs` (add `pub mod metadata;`)
- Create: `src/canonical/metadata.rs` (with `#[cfg(test)] #[path = "metadata_tests.rs"] mod tests;`), `src/canonical/metadata_tests.rs`
- Modify: `src/repository/discovery.rs:328` (`MAX_UNKNOWN_METADATA_DEPTH` is defined as `canonical::metadata::MAX_METADATA_DEPTH`)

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
pub enum MetadataRefusal { InvalidKey, OwnedKey, RepeatedKey, RemoveOnCreate, NullSet, TooDeep, DoesNotReadBack }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataProblem { pub key: String, pub refusal: MetadataRefusal }
impl MetadataPatch {
    pub fn is_empty(&self) -> bool;
    /// Entries in order; for each, the design's rules B.1–B.6 and P-1; the first failure.
    pub fn check(&self, kind: MetadataKind, verb: MetadataVerb) -> Result<(), MetadataProblem>;
    /// Applies a checked patch (design B, "Apply"; R-19 for equal values).
    pub fn apply(&self, unknown: &mut serde_yaml::Mapping);
    /// `[[key,value-or-null],…]`: entry order, nested map keys in byte order, no white space.
    pub fn digest_text(&self) -> String;
}
/// Table A, with the `manyhands_` prefix.
pub fn is_owned_key(kind: MetadataKind, key: &str) -> bool;
/// Table A's named keys only, without the prefix rule: keys `unknown_metadata` never holds (R-10).
pub fn is_never_unknown(kind: MetadataKind, key: &str) -> bool;
```

- [ ] **Step 1: Write the failing tests.** Add `pub mod metadata;` and a `metadata.rs` that holds only the test module declaration, so the tests compile against missing items. In `metadata_tests.rs`:
  - `owned_keys_are_the_ones_the_parser_takes_out`: for each kind, a canonical file holding each named key of table A with a valid value plus `extra: 1`, parsed with `canonical::parse_item`: every named key except `slug`, `parent`, `deps` and `author` is absent from `unknown`, and `extra` is present. Also `is_owned_key(k, "manyhands_x")` for every kind; `is_owned_key(Comment, "author")`; `!is_owned_key(Document, "status")`; `is_never_unknown(Ticket, "status")`, `is_never_unknown(Ticket, "slug")`, `is_never_unknown(Document, "title")`; `!is_never_unknown(Ticket, "manyhands_x")`.
  - `a_patch_is_refused_at_its_first_bad_entry`: one row per refusal, each `check(..) == Err(MetadataProblem { key, refusal })`: `""`, `"a\u{7}b"`, `"a=b"` → `InvalidKey`; ticket `"status"`, document `"title"`, comment `"author"`, any kind `"manyhands_x"` → `OwnedKey`; a key twice → `RepeatedKey`; `Remove` with `Create` → `RemoveOnCreate`; `Set(Value::Null)` → `NullSet` (P-1) while `Set([null])` is `Ok`; a list nested 65 deep → `TooDeep` and 64 deep → `Ok`; and `[("good", Set(1)), ("", Set(1))]` reports key `""`.
  - `values_read_back_as_written`: for each of `"06"`, `"true"`, `"null"`, `"~"`, `""`, `"1e3"`, `"2026-12-04"`, `"a\nb"`, `"\u{0}"`, `3`, `-2`, `u64::MAX`, `1.0`, `2.5`, `-0.0`, `true`, `[1, "x", null]`, `{"b": 1, "a": {"d": 2, "c": 3}}` and a list nested 64 deep: apply `Set` to an empty mapping, `serialize_item` a document holding it, `parse_item` it back; the parsed `unknown` equals the applied mapping; nested map keys are in byte order; `1.0` reads back as a float and `3` as an integer.
  - `apply_keeps_places_and_appends_new_keys`: a parsed ticket whose file holds, in order, `wave: '02'`, `x: 1`, `cycle: C1`, `nested: {b: 1, a: 2}`; apply `[("wave", Set("03")), ("x", Remove), ("component", Set("parser")), ("nested", Set({"a": 2, "b": 1}))]`; the serialized front matter's keys are exactly, in order, `wave` (`'03'`), `cycle`, `nested` (still `b` then `a`: an equal value is left as stored, R-19), `component`, then `id`, `title`, `type`, `status`, `manyhands_managed`, `manyhands_kind`. A second row: removing an absent key leaves the mapping equal.
  - `the_digest_text_is_canonical`: `[("b", Set({"y": 1, "x": [true, null]})), ("a", Remove)]` gives exactly `[["b",{"x":[true,null],"y":1}],["a",null]]`; a patch whose nested map was built in the other key order gives the same text; an empty patch gives `[]`.
- [ ] **Step 2:** `cargo test --all-features --locked --lib canonical::metadata::tests` → FAIL (compile errors: the items do not exist).
- [ ] **Step 3:** Implement the module. Conversion: `is_i64`/`is_u64` numbers become YAML integers, other numbers floats; maps are built in byte order of their keys. `check` rule 6 writes `{key: value}` as YAML and parses it back.
- [ ] **Step 4:** Run each of the five tests by exact name (`--lib canonical::metadata::tests::<test> -- --exact`) → PASS; `cargo clippy --all-targets --all-features --locked -- -D warnings`.
- [ ] **Step 5:** Commit `feat: canonical metadata patch and owned keys`.

### Task 2: Carry an empty patch everywhere, and pin today's digests

**Files:**
- Create: `src/repository/mutation/digest_compat_tests.rs` (declared in `src/repository/mutation/mod.rs` under `#[cfg(test)]`)
- Modify: `src/repository.rs` (`TicketWriteOptions.metadata`; `DocumentWriteOptions`; `save_document_with`), `src/repository/mutation/bind/{ticket,document,comment}.rs`, `src/repository/comment_publication.rs`, `src/bin/manyhands-cli/{authoring,discussion}.rs`, `src/desktop/services/requests/build.rs`, and the E-3 and E-7 sites.

**Interfaces:**
- Consumes: `MetadataPatch`, `is_empty`, `digest_text` (Task 1).
- Produces:
  - `pub metadata: MetadataPatch` on `TicketCreateInput`, `TicketSaveInput`, `DocumentCreateInput`, `DocumentSaveInput`, `CommentAddInput`, and on `TicketWriteOptions` (default empty).
  - `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct DocumentWriteOptions { pub metadata: MetadataPatch }` and `pub fn save_document_with(&self, request: SaveDocumentRequest, options: DocumentWriteOptions)`, returning what `save_document` returns; `save_document` calls it with the default. The options reach `save_document_with_effective_config` (`src/repository.rs:~2820`), which `save_document` and `save_document_with_identity_config_for_testing` also call (the latter with the default).
  - A `metadata: MetadataPatch` field in `TicketBinding`, `DocumentBinding` (empty for a move) and `CommentAddBinding`, set in `From<…Input>`.
  - `pub(crate) fn submit_comment_with_metadata(&self, request: PublishCommentRequest, metadata: &MetadataPatch, author, restart, release_unwritten, synchronize)`; `submit_comment_with` keeps its signature and calls it with an empty patch. `publish_comment_with_config` (with `#[allow(clippy::too_many_arguments)]`) and `checkpoint_comment_locally_with` take `metadata: &MetadataPatch`.

- [ ] **Step 1: Write the characterization test** `requests_without_metadata_digest_as_before` in `digest_compat_tests.rs`: one fixed input of each of `ticket create`, `ticket save`, `document create`, `document save`, `document move` and `comment add` (fixed root, IDs, draft, observation, `parent`, `deps`, comment body), each bound with `From<…Input>` and digested as `reply.rs:45-52` does, with a fixed request ID and a scope key from `ScopeKey::from_stored`; assert each `finish()` equals a hex literal.
- [ ] **Step 2:** Run it on the unchanged code to read the six values, paste them in, run again → PASS (`--lib repository::mutation::digest_compat_tests::requests_without_metadata_digest_as_before -- --exact`). Commit `test: pin request digests without metadata` before any other change.
- [ ] **Step 3:** Add the fields and parameters above, with empty values at every constructor. Each binding's `fields` names `metadata` and adds `.field("metadata", FieldValue::Text(&text))` after its existing fields only when `!metadata.is_empty()`. The domain receives the patch but applies nothing yet: name the still-unused parameters `_metadata` and `_options` (Tasks 4 and 5 rename them). Apply E-3 and E-7, and add `metadata: Default::default()` to the characterization test's own input literals.
- [ ] **Step 4:** `cargo check --all-targets --all-features --locked`; `cargo clippy --all-targets --all-features --locked -- -D warnings`; the desktop check and clippy; the characterization test by exact name → PASS.
- [ ] **Step 5:** Commit `refactor: carry an empty metadata patch through the writes`: the field additions and their empty values only, E-3 and E-7 included, nothing else.

### Task 3: Ticket writes

**Files:**
- Modify: `src/repository.rs` (`apply_ticket_write_options` applies `options.metadata` last, on every path, before its early return for unchanged `deps`), `src/repository/mutation/bind/ticket.rs` (`validate`; the options passed to the domain carry the binding's patch)
- Test: `tests/local_authoring.rs`, `tests/mutation_relationships.rs`, `tests/mutation_replay/{bindings,reenter,cache_loss}.rs`

**Interfaces:**
- Consumes: `TicketWriteOptions.metadata`, `TicketBinding.metadata` (Task 2); `check`, `apply` (Task 1).

- [ ] **Step 1: Write the tests.**
  - `tests/local_authoring.rs`:
    - `ticket_metadata_patch_sets_changes_and_removes_keys_in_place`: a ticket file with `wave`, `x`, `cycle` and a body; `save_ticket_with` whose options set `wave`, remove `x`, add `component`; the file's exact front matter (unknown keys `wave`, `cycle`, `component`, then the known keys) and the body unchanged.
    - `a_metadata_value_64_deep_reads_back`: a save that sets a list nested 64 deep; `show_item` reports it in `unknown_metadata`, not `null`, and no `metadata_not_representable` problem.
  - `tests/mutation_relationships.rs` `a_create_with_deps_parent_and_metadata_retried_after_its_write_writes_once`: as `an_interrupted_create_with_relationships_completes_once_as_first_written` (`:453`), with a patch: stopped at `FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence`, retried; one checkpoint, and the file's front matter `slug`, `parent`, `deps`, then the patch's keys.
  - `tests/mutation_replay/reenter.rs` `a_retry_completes_a_metadata_save_that_stopped_after_its_write`: as `a_retry_finishes_a_request_that_stopped_after_its_write`, with a patch; one checkpoint that holds the patch.
  - `tests/mutation_replay/bindings.rs`, each a ticket save unless named a create:
    - `a_finished_metadata_request_replays_its_stored_answer` (ticket create and save: first assert the file holds the patch; then the same request again gives the stored answer and writes nothing).
    - `the_same_request_with_another_metadata_patch_is_a_mismatch` (`request_mismatch`, nothing written; a regression guard after Task 2).
    - `a_metadata_patch_that_changes_nothing_is_already_applied` (regression guard).
    - `a_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it` (regression guard).
    - `a_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change`.
    - `a_refused_ticket_metadata_patch_writes_nothing` (`invalid_input` for an owned key, a `Remove` in a create and a value 65 deep).
  - `tests/mutation_replay/cache_loss.rs` `a_ticket_create_with_metadata_retried_after_the_cache_is_lost`: the same patch → `already_applied`; another patch → `occupied_path`.
- [ ] **Step 2:** Run each by exact name (`--test local_authoring <test>`, `--test mutation_relationships <test>`, `--test mutation_replay <module>::<test>`, each with `-- --exact`) → FAIL, except the regression guards → PASS.
- [ ] **Step 3:** Implement: `apply_ticket_write_options` applies the patch after the relationship writes, so the domain's create and edit and the binding's `holds` all apply it the same way. The binding gets one helper, `fn write_options(&self) -> TicketWriteOptions { TicketWriteOptions { metadata: self.metadata.clone(), ..self.options.clone() } }`, and uses it both in `holds` (which `prepare` itself calls, through `existing_item` at `bind/ticket.rs:~578` and the stale-token branch of `prepare_save` at `~:630`) and in `call_domain` (`~:707`); `self.options` itself never holds the patch. `validate` runs `check(MetadataKind::Ticket, verb)` and probes with the patch applied to an empty mapping.
- [ ] **Step 4:** The same tests and the characterization test → PASS; clippy.
- [ ] **Step 5:** Commit `feat: ticket create and save take metadata`.

### Task 4: Document writes

**Files:**
- Modify: `src/repository.rs` (document create ~:2960 and edit ~:3017 apply `options.metadata`), `src/repository/mutation/bind/document.rs` (`validate`, `holds`, `call_domain` uses `save_document_with`)
- Test: `tests/local_authoring.rs`, `tests/mutation_replay/{documents,cache_loss}.rs`

**Interfaces:**
- Consumes: `DocumentWriteOptions`, `save_document_with`, `DocumentBinding.metadata` (Task 2).

- [ ] **Step 1: Write the tests.**
  - `tests/local_authoring.rs`: `document_metadata_patch_sets_changes_and_removes_keys_in_place` (as Task 3's, for a document holding `date`, `author`, `status`) and `document_create_writes_its_metadata`.
  - `tests/mutation_replay/documents.rs`:
    - `a_finished_document_metadata_request_replays_its_stored_answer` (create and save; first assert the file holds the patch).
    - `the_same_document_request_with_another_metadata_patch_is_a_mismatch` (save; regression guard after Task 2).
    - `a_document_metadata_patch_that_changes_nothing_on_a_canonical_file_is_already_applied` (regression guard).
    - `a_document_metadata_patch_that_changes_nothing_on_a_non_canonical_file_rewrites_it` (`ok`, the canonical bytes committed; regression guard).
    - `a_document_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it` (regression guard).
    - `a_document_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change`.
    - `a_retry_completes_a_document_metadata_create_that_stopped_after_its_write` and `…_save_that_stopped_after_its_write`.
    - `a_document_move_keeps_every_extra_key_in_place` (regression guard).
    - `a_refused_document_metadata_patch_writes_nothing` (`invalid_input` for `title`, a `Remove` in a create and a value 65 deep).
  - `tests/mutation_replay/cache_loss.rs` `a_document_create_with_metadata_retried_after_the_cache_is_lost` (same patch `already_applied`, another `occupied_path`).
- [ ] **Step 2:** Run each by exact name → FAIL, except the regression guards → PASS.
- [ ] **Step 3:** Implement the domain apply and the binding: a create `holds` when `unknown` equals the patch applied to an empty mapping; a save `holds` when applying the patch to the file's `unknown` changes nothing; a move does not compare it; `validate` checks with `MetadataKind::Document` and probes with the patch applied to an empty mapping. Rename `_options` to `options`.
- [ ] **Step 4:** The same tests and the characterization test → PASS; clippy.
- [ ] **Step 5:** Commit `feat: document create and save take metadata`.

### Task 5: Comment writes and the receipt proof

**Files:**
- Modify: `src/repository.rs` (`checkpoint_comment_locally_with`: the new comment's `unknown` ~:3876, the retry comparison ~:3848, the receipt proof call ~:4043), `src/repository/comment_publication.rs` (`checkpoint_comment` becomes `pub(super)` and drops the clause at ~:932; `prove_comment_receipt` takes the intended `unknown` beside the body), `src/repository/mutation/bind/comment.rs` (`prepare` runs the check beside `author()`; its probe sets a `created_at`)
- Test: `src/repository/comment_publication_tests.rs`; create `tests/mutation_replay/comments.rs` (declared in `tests/mutation_replay.rs`)

**Interfaces:**
- Consumes: `submit_comment_with_metadata` and the `metadata` parameters (Task 2).
- Produces: `prove_comment_receipt(&self, root, binding, request: Option<(&str, &serde_yaml::Mapping)>)`, the body and the intended `unknown` together; callers with a request (`comment_publication.rs:350`, `:413`, `repository.rs:4043`) pass both, `operation resume` (`:517`) passes `None`.

- [ ] **Step 1: Design checkpoint.** Before writing the replay tests, confirm from the code that a `comment add` stopped at `FailurePoint::BeforeCheckpointCommit` (`repository.rs:~4013`) is answered as a stopped journal (`bind/comment.rs:595-604`) and that a retry of the same request re-enters and finishes, as `tests/mutation_replay/reenter.rs` shows for saves. Record the answer in the ledger; if a retry cannot finish it, stop and ask the owner.
- [ ] **Step 2: Write the tests.**
  - `comment_publication_tests.rs` `checkpoint_comment_accepts_extra_keys_and_still_pins_the_commit`: a checkpoint commit whose comment has `reviewed: true` is accepted; one with a wrong message, a wrong parent, or its file at another path is refused.
  - `comment_publication_tests.rs` `a_receipt_with_a_request_compares_the_extra_keys`: with a request whose patch is `{reviewed: true}`, a checkpoint holding `reviewed: false` is `OccupiedItemPath` and one holding `reviewed: true` is proved; with `None`, both are proved.
  - `tests/mutation_replay/comments.rs`:
    - `a_comment_with_metadata_is_checkpointed_and_proved` (no publication remote: `ok`, publication pending; the file's `unknown` is the patch).
    - `a_finished_comment_with_metadata_replays_its_stored_answer` (first assert the file holds the patch).
    - `the_same_comment_request_with_another_metadata_patch_is_a_mismatch` (regression guard after Task 2).
    - `a_comment_with_metadata_retried_before_its_checkpoint_is_checkpointed_once` (stopped at `BeforeCheckpointCommit`, retried: one checkpoint holding the patch).
    - `a_comment_retry_that_finds_other_extra_keys_is_occupied` (stopped at `BeforeCheckpointCommit`; first assert the written file holds the patch; edit a key; retry: `occupied_path`).
    - `a_refused_comment_metadata_patch_writes_nothing` (`author`, `created_by`, a `Remove` and a value 65 deep → `invalid_input`, nothing written).
- [ ] **Step 3:** Run each by exact name (`--lib repository::comment_publication_tests::<test>`, `--test mutation_replay comments::<test>`, each with `-- --exact`) → FAIL, except the regression guard → PASS.
- [ ] **Step 4:** Implement as the design's C "Comments" and R-20 say. Rename `_metadata` to `metadata`.
- [ ] **Step 5:** The same tests and the characterization test → PASS; clippy.
- [ ] **Step 6:** Commit `feat: comment add takes metadata`. The orchestrator adds a **ticket checkpoint comment**: Tasks 1–5 done, tests run by name and counts, named edits applied.

### Task 6: CLI input

**Files:**
- Modify: `src/bin/manyhands-cli/input.rs` (an accessor for the optional object member and a new input error), `src/bin/manyhands-cli/authoring.rs` (four verbs), `src/bin/manyhands-cli/discussion.rs` (`comment add`), the five input schemas, the five example inputs
- Test: `src/bin/manyhands-cli/input_tests.rs`, `tests/cli/{input_schemas,discussion,ticket_authoring,documents}.rs`

**Interfaces:**
- Consumes: `MetadataPatch::check` (Task 1); the `metadata` input fields (Task 2).
- Produces: `InputObject::metadata(&self, kind: MetadataKind, verb: MetadataVerb) -> Result<MetadataPatch, InputError>`: absent → empty; `null` or a non-object → `WrongType { field: "metadata", expected: "an object" }`; a failed check → a new `InputError::Metadata { key: String, reason: &'static str }`, whose detail names `metadata.<key>` through `render::field`. The patch is kept out of `fill::TicketFields` and `fill::DocumentFields`.

- [ ] **Step 1: Write the failing tests.**
  - `input_tests.rs` `metadata_members_become_a_patch_in_key_order`: `{"metadata": {"b": 1, "a": null}}` for `Save` gives entries `a` → `Remove`, `b` → `Set(1)`; the same for `Create` is `InputError::Metadata` naming `a`; `{}` and an absent member give an empty patch; `"metadata": null` and `"metadata": [1]` give `WrongType`.
  - `tests/cli/ticket_authoring.rs` `metadata_sets_and_removes_keys_and_refusals_name_the_key_in_human_output_only`, as a real process:
    - `ticket create` with `metadata`; a `ticket save` sending only the token and `metadata` (removing one key, setting another); `ticket show --json` reads them in `unknown_metadata`, and the title and body are unchanged.
    - A save with `"metadata": {"status": "x"}`: exit 2, `invalid_input`; human stderr contains `metadata.status`; the JSON envelope carries no detail; nothing written. The same refused input with `--id` of a ticket that does not exist answers `invalid_input`, not `item_not_found`, so the check runs before the fill read.
    - `"metadata": null` and `"metadata": [1]`: exit 2, `invalid_input`.
  - `tests/cli/ticket_authoring.rs` `metadata_must_be_an_object_on_every_verb`: for each of `ticket create`, `ticket save`, `document create`, `document save` and `comment add`, `"metadata": null` and `"metadata": [1]` exit 2 with `invalid_input` and write nothing; and `comment add` with `{"author": "x"}` names `metadata.author` in human stderr.
    - A save carrying only `metadata`, and a `comment add` carrying `metadata`, on a lifecycle-closed ticket: `ticket_closed`.
  - `tests/cli/documents.rs` `document_metadata_round_trips_through_create_save_and_show`, and a refused key holding U+009B shown as `\u{9b}` in human stderr.
  - E-1 in `tests/cli/input_schemas.rs` and E-6 in `tests/cli/discussion.rs`.
- [ ] **Step 2:** Run each by exact name (`--bin manyhands-cli input::tests::<test>`, `--test cli <module>::<test>`, each with `-- --exact`) → FAIL.
- [ ] **Step 3:** Implement: each of the five verbs adds `"metadata"` to its `only` list and reads it with `InputObject::metadata` while it reads the input, before any fill read. Each schema gains `"metadata": {"type": "object"}`; each example gains `"metadata": {"wave": "06"}` (the comment example `{"reviewed": true}`).
- [ ] **Step 3b:** Apply E-1, and E-6, which renames the test to `the_input_schema_has_two_required_fields_and_three_optional_and_only_metadata_is_open` and expects the example's fields with `metadata` added.
- [ ] **Step 4:** The same tests, and by exact name: `input_schemas::every_input_schema_uses_only_the_checked_keywords_and_is_closed`, `input_schemas::every_example_input_validates_against_its_schema`, `skills::skill_json_examples_match_their_input_schema`, `authoring_exits::every_c3_example_input_runs`, `discussion::the_example_input_runs_through_the_binary`, `discussion::the_input_schema_has_two_required_fields_and_three_optional_and_only_metadata_is_open`, `inventory::every_input_taking_verb_has_one_schema_and_one_example_and_every_other_takes_none` (all `--test cli`) → PASS; clippy.
- [ ] **Step 5:** Commit `feat(cli): metadata input on create, save and comment add`.

### Task 7: Library filter

**Files:**
- Modify: `src/repository/read/items.rs` (`TicketFilter`, `matches`, `list_items`, a new document list), the module that re-exports `TicketFilter`, `src/bin/manyhands-cli/dispatch.rs:53` (`metadata: Vec::new()`, so the binary builds)
- Test: `src/repository/read/items_tests.rs`, `tests/read_items.rs`; E-2

**Interfaces:**
- Produces:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataMatch { pub key: String, pub value: Option<String> }
// TicketFilter gains: pub metadata: Vec<MetadataMatch>  (default empty)
pub fn list_documents_matching(&self, repo: &ResolvedRepository, metadata: &[MetadataMatch]) -> Result<ItemListDto, ReadError>;
pub(super) fn metadata_holds(values: &serde_json::Map<String, serde_json::Value>, matches: &[MetadataMatch]) -> bool;
// list_items gains `metadata: &[MetadataMatch]`, applied to documents; tickets pass `&[]` and match through TicketFilter::matches.
```

- [ ] **Step 1: Write the failing tests.**
  - `items_tests.rs` `metadata_matches_by_text`, one table over `metadata_holds`: string equal and not equal; `"Open"` does not match `"open"` (R-11); number `6` matches `"6"` and not `"06"`; string `"06"` matches `"06"` and not `"6"`; `true` matches `"true"`; a list matches an element; a nested list and a map never match a value; `null` matches presence only; `""` matches `Some("")` (P-2) and presence; a missing key matches nothing; two matches must both hold.
  - `tests/read_items.rs` `lists_filter_by_metadata`: tickets and documents with metadata; `list_tickets` with a metadata filter, `ticket_readiness` (ready and blocked) and `ticket_plan` with one, and `list_documents_matching`, return only the matching items; a nonconforming entry is still listed.
  - E-2 at its two sites.
- [ ] **Step 2:** Run each by exact name (`--lib repository::read::items::tests::metadata_matches_by_text -- --exact`, `--test read_items lists_filter_by_metadata -- --exact`) → FAIL.
- [ ] **Step 3:** Implement `metadata_holds` (design E, "Filter"); `TicketFilter::matches` also requires it; `list_items` applies its `metadata` to documents; `list_documents` passes `&[]` and `list_documents_matching` the matches; `dispatch.rs:53` names `metadata: Vec::new()`.
- [ ] **Step 4:** The same tests → PASS; clippy; the desktop check and clippy.
- [ ] **Step 5:** Commit `feat: filter lists by metadata`.

### Task 8: CLI filter and human show

**Files:**
- Modify: `src/bin/manyhands-cli/catalog.rs` (a `METADATA` option in `FILTER`, `TICKET_LIST` and `document list`), `src/bin/manyhands-cli/parse.rs` (`ArgAction::Append` for `metadata` in `verb_command`; usage errors in `validate`), `src/bin/manyhands-cli/dispatch.rs` (`ticket_filter` and `document_list` read the matches), `src/bin/manyhands-cli/human.rs` (`item_show`, P-3)
- Test: `src/bin/manyhands-cli/{catalog_tests,human_tests,dispatch_tests}.rs`, `tests/cli/content.rs`; E-4 goldens, E-5

**Interfaces:**
- Consumes: `MetadataMatch`, `TicketFilter.metadata`, `list_documents_matching` (Task 7); `is_never_unknown` (Task 1).
- The option: `option("--metadata", Some("key[=value]"), false, "Filter by an extra front-matter field; repeatable; all must match.")`.

- [ ] **Step 1: Write the failing tests.**
  - `human_tests.rs`: extend `content_show_escapes_metadata_but_preserves_requested_body_bytes` (`:448`) with `unknown_metadata` `{"b": [1, "x"], "a\u{9b}": "\u{9b}31m"}`: after `Team:` the output holds `Metadata: a\u{9b} = "\u{9b}31m"` and then `Metadata: b = [1,"x"]`, keys in byte order whatever the map's order (P-3), and no Cc character anywhere outside the body.
  - `dispatch_tests.rs` `metadata_options_become_matches`: `ticket list --metadata wave=06 --metadata reviewed --metadata a=b=c --metadata empty=` gives four matches, in order: `wave`/`06`, `reviewed`/none, `a`/`b=c`, `empty`/`""`.
  - `tests/cli/content.rs` `lists_filter_by_metadata_and_refuse_keys_they_never_hold`, as a real process: `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` and `document list` with repeated `--metadata` return the matching items; `ticket list --metadata status=open`, `ticket blocked --metadata slug=x`, `document list --metadata title=x` and `ticket list --metadata =x` exit 2 with `usage_error`; `ticket list --metadata manyhands_x=1` is accepted.
  - E-5 in `catalog_tests.rs`; E-4: regenerate the three help goldens with `MANYHANDS_UPDATE_GOLDEN=1` (refused when `CI` is set) and check by `git diff` that only `--metadata` entries were added.
- [ ] **Step 2:** Run each by exact name (`--bin manyhands-cli human::tests::<test>`, `--bin manyhands-cli dispatch::tests::<test>`, `--test cli content::<test>`, each with `-- --exact`) → FAIL.
- [ ] **Step 3:** Implement as the design's E and P-2, P-3 say.
- [ ] **Step 4:** The same tests and, by exact name in `--test cli`: `help::root_help_and_bare_call_match_in_both_modes_without_data`, `help::resource_and_command_help_have_scoped_goldens_without_data`, `help::human_help_is_identical_at_small_and_large_columns_and_matches_root_golden`, `inventory::every_verb_s_own_help_answers_with_its_catalog_options`, `skills::skill_commands_are_catalogued`; and `--bin manyhands-cli catalog::tests::catalog_publishes_only_the_available_verbs_options_and_requirements` → PASS; clippy.
- [ ] **Step 5:** Commit `feat(cli): --metadata filter and metadata lines in show`. The orchestrator adds a **ticket checkpoint comment**: Tasks 6–8 done, tests run by name and counts, named edits applied.

### Task 9: RFCs and skills

**Files:**
- Modify: `docs/RFC/canonical-content-and-comment-schema.md`, `docs/RFC/cli-contract.md`, `docs/RFC/ticket-relationships-and-short-codes.md`; in both `skills/` and `.agents/skills/`: `manyhands-tickets/SKILL.md`, `manyhands-documents/SKILL.md`, `manyhands-comments/SKILL.md`, `manyhands-finding-work/SKILL.md`, `manyhands-overview/references/cli-conventions.md`, `manyhands-overview/references/errors-and-exit-codes.md`

- [ ] **Step 1:** Write each amendment the design's "Document amendments" lists, dated 2026-12-04 and naming vh-4wqvr, at the lines it cites, with P-1 and P-2 included; taxonomy and CLI-table rows put `--metadata` in the second column.
- [ ] **Step 2:** Update the skills per R-18: the create, save and add tables gain `metadata` with an example in a `json schema=…` block; "send only the keys you change" (R-16); the list filters; the `show` lines; each marked "on a build with front-matter metadata (vh-4wqvr)", with what 0.2.2 answers instead. The `Minimum CLI version` line stays. Make the same edit in both trees.
- [ ] **Step 3:** The modules `--test cli skills::` (all of the skills checks) and `--test cli recovery_tables::` (which parses `cli-contract.md`), and by exact name `--test cli inventory::the_catalog_and_the_rfc_taxonomies_name_the_same_verbs -- --exact` → PASS, more than zero tests run each.
- [ ] **Step 3b:** The orchestrator updates the design document for P-1–P-3 as approved (sections B and E, and its Review record), with `document show` and `document save` from the main checkout, and publishes it with `item sync`.
- [ ] **Step 4:** Commit `docs: front-matter metadata in the RFCs and skills`.

### Task 10: Review-ready and close

- [ ] **Step 1:** `git fetch origin`; if main moved, `git merge origin/main`; `git merge-tree --write-tree HEAD origin/main` is clean.
- [ ] **Step 2: Static gates:** `cargo check --all-features --locked`; `cargo fmt --check`; `cargo clippy --all-targets --all-features --locked -- -D warnings` → clean.
- [ ] **Step 3: Fast tier** exactly as AGENTS.md lists it, with `--no-fail-fast` → PASS (the three known scheduler flakes rerun alone by exact name if they fail).
- [ ] **Step 4: SSH targets**, each as `cargo test --all-features --locked --test <target>`: `mutation_remote`, `comment_publication`, `cli_remote` → PASS. Record their times.
- [ ] **Step 5:** A fresh whole-branch reviewer on the most capable model, against the design (with P-1–P-3) and this plan. Fix what it finds and re-review the fixes; then rerun the static gates and every test target whose code or tests the fixes changed (an SSH target only if its own paths changed), and record them in the ledger.
- [ ] **Step 6:** The orchestrator commits any owned edit of the ticket's `ticket.md`, saves the status `review_ready` from the main checkout, and adds the review-ready comment: gates, tiers and times, the review result, named edits applied, and the merge notes (no registry migration; the skills' `Minimum CLI version` is raised at the next release; native CI after merge on the owner's dispatch).
- [ ] **Step 7:** After the owner's review approval: add the approval and verification comment; ask which status the ticket ends with and save it; check `git -C <worktree> status --short --ignored` and the nested-repository `find` (tickets skill) and tell the owner what they show; `ticket close --prepare`, show the preview and wait; confirm only after the owner's OK, with the key loaded in ssh-agent. Then, with the owner's go-ahead, set the design's and this plan's status line to implemented, save, and `document promote` each (show then wait). Delete `target/4wqvr` afterwards.

## Plan Self-Review

**"Required outcomes", row by row:**

| Design row | Tickets | Documents | Comments |
| --- | --- | --- | --- |
| Sets, changes, removes; create or add sets | T3 `ticket_metadata_patch_sets_changes_and_removes_keys_in_place`, T6 CLI round trip | T4 `document_metadata_patch_sets_changes_and_removes_keys_in_place`, `document_create_writes_its_metadata` | T5 `a_comment_with_metadata_is_checkpointed_and_proved` |
| Same request after it finished | T3 `a_finished_metadata_request_replays_its_stored_answer` | T4 `a_finished_document_metadata_request_replays_its_stored_answer` | T5 `a_finished_comment_with_metadata_replays_its_stored_answer` |
| Crash between write and checkpoint | T3 `a_retry_completes_a_metadata_save_that_stopped_after_its_write` | T4 `a_retry_completes_a_document_metadata_{create,save}_that_stopped_after_its_write` | T5 `a_comment_with_metadata_retried_before_its_checkpoint_is_checkpointed_once` |
| Ticket create with deps, parent and a patch, crashed | T3 `a_create_with_deps_parent_and_metadata_retried_after_its_write_writes_once` | — | — |
| Same request ID, another patch | T3 `the_same_request_with_another_metadata_patch_is_a_mismatch` | T4 `the_same_document_request_with_another_metadata_patch_is_a_mismatch` | T5 `the_same_comment_request_with_another_metadata_patch_is_a_mismatch` |
| A patch that changes nothing | T3 `a_metadata_patch_that_changes_nothing_is_already_applied` | T4 `…_on_a_canonical_file_is_already_applied`, `…_on_a_non_canonical_file_rewrites_it` | — |
| Stale token, file as intended | T3 `a_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it` | T4 `a_document_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it` | — |
| Stale token, another writer changed the key | T3 `…_after_another_writer_changed_the_key_is_an_external_change` | T4 `a_document_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change` | — |
| Create with the item there, no record | T3 `a_ticket_create_with_metadata_retried_after_the_cache_is_lost` | T4 `a_document_create_with_metadata_retried_after_the_cache_is_lost` | — |
| `document move` keeps the keys | — | T4 `a_document_move_keeps_every_extra_key_in_place` | — |
| Refused key, remove in a create, too deep | T3 `a_refused_ticket_metadata_patch_writes_nothing`; T1 `a_patch_is_refused_at_its_first_bad_entry`; T6 CLI | T4 `a_refused_document_metadata_patch_writes_nothing`; T6 | T5 `a_refused_comment_metadata_patch_writes_nothing`; T6 `metadata_must_be_an_object_on_every_verb` (the key named for `comment add`) |
| `"metadata": null`, non-object | T6 `input::tests::metadata_members_become_a_patch_in_key_order`, `ticket_authoring::metadata_must_be_an_object_on_every_verb` | T6 `ticket_authoring::metadata_must_be_an_object_on_every_verb` | T6 `ticket_authoring::metadata_must_be_an_object_on_every_verb` |
| Lifecycle-closed ticket | T6 `ticket_authoring::metadata_sets_and_removes_…` (save) | — | T6 (comment add) |
| 0.2.2 request retried | T2 `requests_without_metadata_digest_as_before` | T2 | T2 |
| Comment, no publication remote | — | — | T5 `a_comment_with_metadata_is_checkpointed_and_proved` |
| Comment retry, other extra keys | — | — | T5 `a_comment_retry_that_finds_other_extra_keys_is_occupied`, `a_receipt_with_a_request_compares_the_extra_keys` |

**Design items:**

| Design item | Task |
| --- | --- |
| Decisions 1, 4, 11; A; B "Check"; P-1 | 1 (table), 3–5 (bindings), 6 (CLI) |
| Decision 2; B "Conversion"; R-5, R-7; depth 64 | 1; 3 (`a_metadata_value_64_deep_reads_back`) |
| Decision 3; B "Apply"; R-4, R-19 | 1, 3, 4, 5 |
| Decisions 5 (show, lists), 6; E; R-10, R-11, R-15; P-2, P-3 | 7, 8 |
| Decisions 5 (comments), 8, 10; C "Comments"; R-13, R-20 | 5 |
| Decision 7; R-1, R-14 (desktop untouched) | 2 |
| Decision 12; D | 6 |
| C "Bindings"; facts 8, 9 | 2, 3, 4, 5 |
| C "Digests"; R-2, R-3 | 1 (`the_digest_text_is_canonical`), 2 (characterization); mismatch rows in 3, 4, 5 |
| R-9, R-17; E-1, E-6 | 6 |
| R-12 | 4 |
| R-16, R-18; Document amendments | 9 |
| E-2 | 7 |
| E-3, E-7 | 2 |
| E-4, E-5 | 8 |
| Non-goal: closed tickets answer `ticket_closed` | 6 |
| Verification | 10 |

## Review record

| Source | Concern | Resolution |
| --- | --- | --- |
| Review round 1, contract and consistency (draft `fca1b084`) | 1 Blocking (a "Required outcomes" row without a test), 10 Important, 11 Minor | All applied: the outcome table above, tests added to Tasks 3–6 and 8, module-qualified exact names and the zero-test rule, Task 10 reruns after review fixes, the named edit sites listed, P-1, status words and authorization added to the owner questions |
| Review round 1, source and feasibility (draft `fca1b084`) | 1 Blocking (Task 7 left `dispatch.rs:53` unbuilt), 5 Important, 8 Minor | All applied: `dispatch.rs:53` in Task 7; Task 1's stub module; `_metadata`/`_options` and the clippy allow in Task 2; `checkpoint_comment` raised to `pub(super)`; P-3; regression guards marked; Task 5's design checkpoint and `comments.rs`; named verification tests and the golden update variable |
| Review round 2, scoped re-review (revision `6890c397`) | 0 Blocking, 3 Important (E-6's renamed test run by its old name; the patch unseen by `holds` inside `prepare`; tests marked FAIL that already pass), 6 Minor | All applied: E-6's new name; `write_options()` in Task 3; regression guards and file assertions; comment and five-verb CLI refusal rows; `Default::default()` for E-3; the design update in Task 9; the skills module run; clippy in Tasks 6 and 8; `save_document_with_effective_config`. These edits had no independent review |
