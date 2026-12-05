# Execution ledger: project-defined front-matter fields (vh-4wqvr)

Ticket `01M90D98FFCP5BR6S9QRAFWG80` (vh-4wqvr). Plan: managed document `01M90N5HABGPG2FMXQ5XA9T1Z9`, `docs/plans/2026-12-04-front-matter-metadata-implementation.md`, approved 2026-12-04 at `c4294c88` (all owner questions as recommended; implementation authorized; subagent-driven). Design: managed document `01M90FST78CE4J2MCZDAH36FC2`, approved at `fd9dfb5e`.

Execution: subagent-driven; implementers are the `cycle-implementer` agent (Sonnet 5.5, high effort); task reviewers chosen by risk; the final whole-branch review on the most capable model. Only the orchestrator writes this ledger, saves status, comments and publishes.

## Task 0: preflight

- 2026-12-04. Fetched; `origin/main` = `54e47e5c19476797f41afacca47d02638088d09c` (0.2.2). Ticket HEAD before and after `git merge origin/main`: `91b8bf6414579955ba7298d1a2a90ad95c75422c` (already up to date; `merge-base --is-ancestor` passed). Never rebased.
- Citations: main has not moved since the design and plan reviews read it at `54e47e5c` (rounds 1–2 of each verified every cited line, and the plan's round-2 reviewer checked every "Named edit sites" literal with a brace-balancing script). No drift.
- Sweep (plan Task 0 Step 2):
  - `unknown.is_empty()`: `src/repository.rs:3848` and `src/repository/comment_publication.rs:933` (both changed by Task 5, as planned); `src/repository/mutation/bind/document.rs:327` (Task 4); `src/repository/remote/state.rs:2898` and `state_tests.rs:5078` (remote configuration, unrelated); `tests/comment_publication.rs:673`, `tests/local_authoring.rs:3953`, `:4606`, `:8228`, `tests/canonical_foundation.rs:2119`, `:2128`, `tests/repository_enablement.rs:3794`: each asserts an empty `unknown` after a write that sends no metadata, which stays true. No break.
  - `"Unknown input field`: `discussion_tests.rs:93` (`extra`), `conflict_tests.rs:133`, `:139`, `tests/cli/polling.rs:355`: none names `metadata`. No break.
  - `CommentAddBinding {`: only E-7 (`comment_tests.rs:117`).
  - `submit_comment_with(`: 9 test call sites, unchanged because its signature stays (plan Task 2).
  - `prove_comment_receipt(`: 4 callers, all in `src/` (Task 5).
  - `additionalProperties`: `tests/read_contract.rs` (output schemas, unchanged), `tests/cli/input_schemas.rs` (E-1), `tests/support/schema.rs` (no change).
  - `cli_input_v1` users that read the five examples Task 6 changes: `tests/cli/ticket_authoring.rs:175` (`create_input`, used to create and then compare items before and after: unaffected by an added key), `:985` (`ticket_save` example run verbatim), `tests/cli/authoring_exits.rs:525`, `:549`, `:664` (run as inputs), `tests/cli/inventory.rs:546` and `authoring_exits.rs:890` (validated against schemas). No assertion on an example's exact fields except E-6.
  - RFC counts: `cli-contract.md:425`, `:454`, `:516` (Task 9).
  - Shared test support: E-3 edits `tests/support/mutation.rs`, compiled into every target that uses `support`, SSH targets included. The edits add only an empty patch to constructors, which `cargo check --all-targets` proves; no SSH target beyond `mutation_remote`, `comment_publication` and `cli_remote` is selected for them (plan Global Constraints).

## Pre-flight scan

| Tasks | Shared file or interface | Found |
| --- | --- | --- |
| 1 → 2–8 | `canonical::metadata` (`MetadataPatch`, `check`, `apply`, `digest_text`, `is_owned_key`, `is_never_unknown`) | Produced in 1, consumed with the same names in 2 (`is_empty`, `digest_text`), 3–5 (`check`, `apply`), 6 (`check`), 8 (`is_never_unknown`). Consistent. |
| 2 → 3, 4, 5 | binding `metadata` fields; digest field only when not empty | 3, 4, 5 mark their mismatch tests as regression guards because Task 2 already adds the digest field. Consistent. |
| 2 → 4 | `DocumentWriteOptions`, `save_document_with`, `_options` in `save_document_with_effective_config` | 4 renames `_options` and applies it. Consistent. |
| 2 → 5 | `submit_comment_with_metadata`, `_metadata` parameters | 5 renames `_metadata` and changes `prove_comment_receipt`'s signature (four callers, all in `src/`). Consistent. |
| 2 → 6 | CLI constructors pass an empty patch | 6 replaces them with the parsed input. Consistent. |
| 3 | `apply_ticket_write_options` applies the patch; `write_options()` helper in `holds` and `call_domain` | Self-consistent: the helper keeps `self.options` free of the patch, so `prepare` and re-entry agree. |
| 3, 4 ↔ `tests/mutation_replay/cache_loss.rs`, `bindings.rs`, `documents.rs` | new tests in existing modules | Distinct names; no collision (checked by the plan's round-2 reviewer). |
| 5 | creates `tests/mutation_replay/comments.rs` | Must be declared in `tests/mutation_replay.rs` as the other modules are. Consistent. |
| 6 → 9 | schemas gain `metadata`; skills' `json schema=` examples validated against them | 9 runs after 6. Consistent. |
| 7 → 8 | `MetadataMatch`, `TicketFilter.metadata`, `list_documents_matching`; `dispatch.rs:53` | 7 sets `metadata: Vec::new()` at `dispatch.rs:53` so the binary builds; 8 fills it. Consistent. |
| 6, 8 ↔ E-4, E-5, E-6 | help goldens, catalog test, renamed discussion test | 6 renames E-6 and runs it under the new name; 8 regenerates E-4 with `MANYHANDS_UPDATE_GOLDEN=1`. Consistent. |
| 9 Step 3b | the design document | Orchestrator work (P-1–P-3), not an implementer's. |
| 1 (own text) | `values_read_back_as_written` includes `"\u{0}"` and `-0.0` | The design's round-1 reviewer read `serde_yaml` and found both round-trip; if one does not, the design's R-7 refusal is the authority and the row moves to the refusal test. |
| 1 (own text) | `apply_keeps_places_and_appends_new_keys` | Expected order `wave, cycle, nested (b, a), priority, id, title, type, status, manyhands_managed, manyhands_kind` agrees with `serialize_item` and R-19. |
| 6 (own text) | the CLI test on a lifecycle-closed ticket | Fixtures hold a closed ticket (`tests/fixtures/cli_v1/ticket_save_ticket_closed.json` exists). Consistent. |

Rulings:

- Ruling: Task 0 is done by the orchestrator, with no implementer — it is ledger, status and comment work, which the plan's Roles reserve to the orchestrator — cost if wrong: none.
- Ruling: this file is the durable ledger; the SDD workspace's `progress.md` holds only its identity line and task completion lines — one record, committed and published with the branch — cost if wrong: none.

## Tasks
- Main moved during Task 0: the start comment's `comment add` merged `origin/main` `2b349481` (vh-bwrpp, key-file browse: `src/desktop/view/settings/keys*`, `keyboard_tests/settings.rs`, `copy_tests.rs` and its documents) into the ticket branch as `4cec426f` ("Merge primary into ticket …") and published it. No file of this plan's is touched; no plan change.
- Status saved `in_progress` (request in the session's ID file); start comment `01M90RVNHPGMGWGDDGMQKZQ8YN`.

### Task 1
- BASE `21032dbe`. Implementer dispatched (cycle-implementer, Sonnet 5.5 high).
- Commit `06dc4dff` feat: canonical metadata patch and owned keys. Tests (implementer): `--lib canonical::metadata::tests` 5 passed (RED was a compile failure), each also by exact name (1 each); clippy all-targets all-features and fmt clean.
- Task review (Sonnet): spec ✅, quality approved; 0 Critical, 0 Important, 4 Minor carried to the final review: no `DoesNotReadBack` row (hard to produce from JSON); a repeated sort-by-key step (`metadata.rs:298`, `:330`); silent fallbacks `unwrap_or(0.0)`/`unwrap_or_default()` for unreachable non-finite cases (`:289-292`, `:311`); a redundant `super::` path in a test (`metadata_tests.rs:770`).
- Task 1: complete (commits 21032dbe..06dc4dff, review clean).

### Task 2
- BASE `a4ee227f`. Implementer dispatched.
- Ruling: the desktop gate is `cargo check --features desktop --locked` and `cargo clippy --features desktop --locked -- -D warnings`, without `--all-targets` — the plan's `--all-targets` form cannot build the desktop test targets, which need `desktop-test-support` (Cargo.toml:12; 41/47 errors, all missing `gpui_kit::TestAppContext`), and `--all-features --all-targets` already builds and lints them (as the vh-f3wts plan ran it) — cost if wrong: none; desktop test code is still checked by the all-features gate.
- Commits `542fa83f` test: pin request digests without metadata (the characterization test alone; passes on unchanged code) and `74d258dd` refactor: carry an empty metadata patch through the writes (E-3 and E-7 at exactly the listed sites, no extra site). Tests (implementer): `--lib repository::mutation::digest_compat_tests::requests_without_metadata_digest_as_before` 1 passed before and after; check, fmt and clippy (`--all-targets --all-features`) clean; desktop check and clippy clean as ruled above. The six digest literals in `542fa83f` and `74d258dd` are identical (controller check).
- The implementer added `|| !metadata.is_empty()` to `publish_comment_with_config`'s choice of `checkpoint_comment_locally_with` (only that function takes the patch); behaviour is unchanged for an empty patch. One shared helper, `bind::metadata_field`, adds the digest field.
- Task review (Sonnet): spec ✅, quality approved; 0 Critical, 0 Important, 1 Minor carried to the final review: the characterization test pins comment add only with `parent_id`/`created_by` absent and tickets only with `Set` relationships; a later task that edits `fields` should extend it.
- Task 2: complete (commits a4ee227f..74d258dd, review clean).

### Task 3
- BASE `ef746b02`. Implementer dispatched.
- Commit `d882f50d` feat: ticket create and save take metadata. Implementer: 11 new tests (8 failed first, 3 regression guards passed first); characterization test, clippy, fmt green; no pre-existing test edited. It used `git stash` for its before-implementation runs; the stash list is empty afterwards (controller check), and later dispatches forbid it.
- Task review (Opus, for the replay and `holds` semantics): spec ✅, quality approved; 0 Critical, 0 Important, 3 Minor carried to the final review: the `holds` doc comment (`bind/ticket.rs:316-320`) does not mention the patch; the create-retry test passes the same slug, so adoption is not observable (as in the existing test it mirrors); the re-entry test reads the patch from the worktree rather than from the commit.
- Task 3: complete (commits ef746b02..d882f50d, review clean).

### Task 4
- BASE `a90e5896`. Implementer dispatched.
- Commit `debf3697` feat: document create and save take metadata. Implementer: 13 new tests (8 failed first, 5 regression guards passed first); `mutation_replay documents::` 26/26; characterization test, clippy, fmt green; no pre-existing test edited. It wrote the domain change before the tests and showed RED by reverting `src/repository.rs` with `git checkout` and restoring it (no stash); the worktree is clean apart from this ledger (controller check).
- Task review (Opus): spec ✅, quality approved; 0 Critical, 0 Important, 2 Minor carried to the final review: (1) `documents::a_document_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it` uses a fixture document with no extra keys, so it cannot tell the save rule ("applying the patch changes nothing") from the create rule; commit an unnamed key first so it pins the save rule — worth fixing in the final fix wave; (2) a dead `Verb::Move` arm in the document binding's `validate` (`bind/document.rs:391-394`).
- Task 4: complete (commits a90e5896..debf3697, review clean, 2 Minor parked).

### Task 5
- BASE `877fcb94`. Implementer dispatched (with the Step 1 design checkpoint).
- Commit `4c56daaa` feat: comment add takes metadata. Design checkpoint (Step 1): yes — a comment add stopped at `BeforeCheckpointCommit` stays a pending journal row with its binding kept, and a retry (reenter → rerun → submit(restart=true)) commits one checkpoint (the retry test confirms: same operation ID, one checkpoint). Implementer: 8 new tests (2 lib, 6 `mutation_replay comments::`; the mismatch test a regression guard); characterization test, check, clippy, fmt green; no pre-existing test edited. A retry that finds an edited key answers outcome `partial`, code `occupied_path` (the first attempt's file stays written, checkpoint pending); sent to review as a named risk.
- Task review (Opus): spec ✅, quality approved; 0 Critical, 0 Important, 3 Minor carried to the final review: `check_metadata` rebuilds the patch-applied mapping inline (`bind/comment.rs:516-517`) instead of reusing `comment_publication::intended_unknown`; the retry test asserts only `outcome != Success` for the stop; a test picks its expectation by string comparison.
- Ruling: the design's last comment row ("a retry that finds a file, or a checkpoint, with other extra keys → `occupied_path`") holds for a file before its checkpoint (end to end, tested) and for the receipt proof with a request (tested at the proof level); a retry that finds an already committed checkpoint with other keys and no recorded receipt answers `recovery_required` end to end, exactly as a retry that finds a different body does today (`comment_publication.rs:375-393` swallows the proof's refusal; the local writer refuses with `recovery_error` at `repository.rs:3762-3770`/`:3802`) — recovery is unchanged in kind, as the design requires, and changing it would change recovery semantics — cost if wrong: that one race reads `recovery_required` rather than `occupied_path`; Task 9's design update corrects the row's wording.
- Task 5: complete (commits 877fcb94..4c56daaa, review clean, 3 Minor parked).

### Task 6
- Ticket checkpoint comment `01M90WFV3D7VHS019SQKE72XP2` (Tasks 1–5), published at `3026f18f`.
- BASE `3026f18f`. Implementer dispatched.
- Commit `5fbeb39b` feat(cli): metadata input on create, save and comment add. Implementer: 4 new tests and E-1/E-6 RED then GREEN; the 7 Step-4 tests pass; clippy clean. Controller ran the `cli` modules that read the changed examples (a named doubt): `ticket_authoring::` 33 passed, `documents::` 28, `discussion::` 16, `repair::` 16.
- Task review (Sonnet): spec ✅, quality approved; 0 Critical, 0 Important, 3 Minor carried to the final review: the five-verb object test has no positive control per verb; a null member on a create is refused with its key only at the unit level; two `impl InputError` blocks in `input.rs`.
- Task 6: complete (commits 3026f18f..5fbeb39b, review clean, 3 Minor parked).

### Task 7
- BASE `1abe7138`. Implementer dispatched.
- Commit `aaf4c61c` feat: filter lists by metadata. Implementer: `metadata_matches_by_text` and `lists_filter_by_metadata` RED then GREEN; the tests at the two E-2 sites pass; clippy, fmt and the desktop gate clean; no other test edited.
- Task review (Sonnet): spec ✅, quality approved; 0 Critical, 0 Important, 3 Minor carried to the final review: `lists_filter_by_metadata` never filters out a dependency while keeping its dependent (readiness independence is pinned by structure, not by the test); a `PlanDto` mapping closure written twice in that test; no `[""]` list row in the unit table.
- Task 7: complete (commits 1abe7138..aaf4c61c, review clean, 3 Minor parked).

### Task 8
- BASE `017d4ae4`. Implementer dispatched.
- (Task 9 Step 3b, done early by the orchestrator while Task 8 ran.) The design document is amended for P-1–P-3 (B rule 4a; E, human show and filter) and for the Task 5 ruling (the comment retry outcome row split in two), with two Review record rows; saved and published at `4cbce63e`.
- Commit `9e12a196` feat(cli): --metadata filter and metadata lines in show. Implementer: 4 new or extended tests RED then GREEN; the Step-4 help, inventory, skills and catalog tests pass; E-4 goldens regenerated with `MANYHANDS_UPDATE_GOLDEN=1`, 60 insertions, 0 deletions, only `--metadata`; fmt, check, clippy clean.
- Task review (Sonnet): spec ✅, quality approved; 0 Critical, 0 Important, 2 Minor carried to the final review: no test pins the usage-error message text; a key containing ` = ` makes a `Metadata:` line ambiguous to read (the format is fixed by R-15). The filter accepting a key with control characters was judged acceptable (decision 11 governs writes; R-10 the filter's refusals).
- Task 8: complete (commits 017d4ae4..9e12a196, review clean, 2 Minor parked).

### Task 9
- Ticket checkpoint comment `01M90XQGD8Z86T43PFET84XR75` (Tasks 6–8), published at `4c513c3d`.
- BASE `4c513c3d`. Implementer dispatched (Step 3b already done).
- Commit `9f16c9a4` docs: front-matter metadata in the RFCs and skills (3 RFCs; six skill files in each of `skills/` and `.agents/skills/`). Implementer: `cli skills::` 8 passed, `cli recovery_tables::` 5, `inventory::the_catalog_and_the_rfc_taxonomies_name_the_same_verbs` 1. The design's cli-contract line numbers had drifted; sites were found by text. `tests/cli/skills.rs` reads only `skills/`.
- Task review (Sonnet): spec ✅, quality approved; 0 Critical, 0 Important, 4 Minor carried to the final review: an awkward phrase in `cli-conventions.md:13` ("the tasks' skills give the rules"); a run-on `ticket show` sentence in the tickets skill; the filter's refused-key list repeated in three places (a maintenance risk); and an older, unrelated inaccuracy in `cli-contract.md` (`Merged at:` placement, from vh-ssepw), not part of this diff.
- Task 9: complete (commits 4c513c3d..9f16c9a4, review clean, 4 Minor parked).

### Task 10
- Step 1: main moved again (`4a26537e`: the research document `01M7ZBC57ZWK73V9Q9RQTNS76E` promoted, `docs/research/implementation_queues.md` only); merged into the ticket branch as `c952c607`, never rebased.
- Ruling: the final whole-branch review and its single fix wave run before the static gates, the fast tier and the SSH targets, so those run once on the final tree — the plan's Task 10 order would rerun every target a fix touched — cost if wrong: none; the same gates run on the same final tree.
- Final whole-branch review (Opus) dispatched on `4a26537e..c952c607`.
- Final review (Opus): ready to merge with fixes; 0 Critical, 0 Important, 4 Minor. Of the parked task Minors it marks two "fix before merge" (T3 `holds` doc comment; T4 stale-token fixture) and the rest "leave", with reasons. Fix wave: the T4 fixture, the T3 comment, doc comments on `save_document_with` and `TicketWriteOptions.metadata` (the patch must have passed `check`), the errors skill's quoted message (no inner backticks, both trees, plus the tickets skill and the CLI contract), and the `usage_error` row's ticket-only keys (both trees).
- Ruling: final-review Minor 4 (the save re-entry tests cannot catch a patch lost on re-entry, because the first attempt already wrote the patched file) is left as noted — the create retry tests do discriminate, and `write_options()` and the document binding's direct use of `self.metadata` guarantee it by construction — cost if wrong: a future regression that drops the patch on save re-entry only would go unseen by those two tests.
- Ruling: the other parked Minors stay as the final review triaged them ("leave"), and the older `Merged at:` inaccuracy in `cli-contract.md` (from vh-ssepw) is outside this ticket — cost if wrong: cosmetic and documentation debt.
- Fix wave: commit `74b9e628` fix: final review findings for front-matter metadata. Implementer: the stale-token test 1 passed (now with `zeta: kept` committed first); `cli skills::` 8; `cli recovery_tables::` 5; fmt and clippy clean.
- Scoped re-review of the fix wave (Sonnet): all five findings ✅ addressed; the strengthened test would fail under the create rule; no new issue; edited skill lines identical in both trees. Fix round clean.
- Static gates on `74b9e628` (16:43–16:44 UTC): `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, all exit 0.
- Fast tier started on `74b9e628` (with `--no-fail-fast`).
- Fast tier on `74b9e628` (16:44–18:35 UTC, about 1 h 51 min on a loaded machine; the lib target alone 48 min): 30 test binaries, 6772 passed, 3 failed. The three failures are the known desktop scheduler flakes in `--bin manyhands` (`attention_answer_tests::check_now_failure_becomes_attention`, `loop_tests::user_job_waits_for_retirement`, `attention_tests::unlock_after_cancelled_prompt`); rerun alone by exact name on the same tree, all 3 pass (9 s).
- Owner note (2026-12-04, during the fast tier): `priority` is becoming a standard ticket field, so this branch's tests and examples must not use it as a project key. The implementation-queues PRD now on main names `queue`, `priority` and `assignee` as the official fields and estimates, labels and due dates as planning fields to come, so `estimate` goes too. Renamed to `component` (`parser`) in `metadata_tests::apply_keeps_places_and_appends_new_keys`, `local_authoring` `ticket_metadata_patch_sets_changes_and_removes_keys_in_place`, `mutation_replay` `bindings::a_finished_metadata_request_replays_its_stored_answer` (helper `wave_and_component`) and `reenter::a_retry_completes_a_metadata_save_that_stopped_after_its_write`; the tickets skill (both trees: prose list now `wave`, `cycle`, `component`, `customer`, and the save example's `"estimate": 3` is now `"cycle": 4`) and the canonical-content RFC amendment. The design's Intent sentence and the plan's two test descriptions were saved to match (design `c411bec7`, plan `f0f8beef`, both published). These are tests this ticket added, not pre-existing ones, so no E-n. Uses of `priority`, `labels` and `estimate` as unknown metadata already on main (`tests/fixtures/{cli_v1,read_v1}/…`, `tests/read_items.rs`, the desktop conflict tests) are left for the work that makes them standard.
- After the rename: `cargo fmt` no change; the four renamed tests by exact name pass (1 + 1 + 2), and `cli skills::` 8 passed.
- Main moved again (`1b026249`: the implementation-queues PRD promoted, docs only); merged into the ticket branch as `75f94380`, never rebased; `git merge-tree --write-tree HEAD origin/main` clean. Static gates on `75f94380` (18:37–18:38 UTC): check, fmt and clippy all exit 0.
- SSH targets on `75f94380`, one at a time: `mutation_remote` 811 SSH cases passed (18:38–19:30 UTC, 51 min 45 s including a 51 s build), `comment_publication` 41 passed (2 min 40 s), `cli_remote` 167 passed (13 min 5 s). All exit 0.
- Review-ready: status `review_ready` and the review-ready comment.
