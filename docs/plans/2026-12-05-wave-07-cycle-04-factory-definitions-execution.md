# Wave 07 Cycle 04 Execution Ledger

Ticket vh-r0fxr (`01M91AM397WJBTKNPQ4TMS3ZZ5`), worktree `.manyhands/worktrees/01M91AM397WJBTKNPQ4TMS3ZZ5`, branch `manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`. Plan: managed document `01M945PH05C73TJBRCYTXQCH6Z` at `d832acae`; design `01M945PG5NWN0HHTX3QEBZ5SES` at `b64c46ff`; Cycle document `01M945PFB20KABZHQ30V1YM6B1` at `0ba32421`. Each is on its own document branch until it is promoted after closure.

## Approval

The owner approved the three documents at revision 4 on 2026-12-05 without a further review round (Cycle document decision 16), approved the named edits E-1 to E-26, chose subagent-driven execution (implementer `cycle-implementer`, Sonnet 5.5 at high effort; the most capable model for Task 6's design checkpoint and the final review), and authorized implementation. Revision 4 has not been independently reviewed; the write's recovery is settled test-first at Task 6's checkpoint (design R-37, R-47).

## Baseline

- Merge: `origin/main` `bf58dbc1` was already in the branch (merged at `ced86d39` during planning); `git merge origin/main` was a no-op. `HEAD` before and after: `09d97769` (planning, approval and Cycle 02's comments since). `git merge-base --is-ancestor origin/main HEAD`: yes. Worktree clean. Pushed.
- Cycle 02 (vh-s86v0): not merged at Task 0 (no commit naming `01M91AKXWABH7V40A19JQ0ZV8E` on `origin/main`). Its session holds no cargo and asks for a window when it needs one.
- Baseline build: `devenv shell -- cargo check --all-features --locked`, exit 0, 59 s.

## Task log

### Task 0

- Steps 1, 2 and 5: see Baseline.
- Step 3 (citations): every name, path and count of design F-1 to F-18 and E-1 to E-26 holds at `09d97769`; the pinned counts (48, 85, 24, `HOMES` 50, `DATA_ROOTS` 81, `DESIGN_CODES` 76, `LOCAL_ACTIONS` 17, `ACTION_WORDS` 24, the C5 unions 49 and 52, the audit's C5 bindings 11) are as the design says. Sixteen corrections, none changing a decision:
  - C-1: `resolve_identity(&local_config, &local_config, …)` is `src/repository.rs:6328`; the level-by-level read is `deciding_identity` (:13271); the first-parent table test is `the_configuration_check_takes_an_index_entry_from_first_parent_history_only` (:14782).
  - C-2: `commands!` is defined at `command.rs:10` and invoked at :37; `pub enum Mutation` is `mutation/mod.rs:689`, with total matches `kind()` :750, `confirmed()` :808, `into_binding()` :878.
  - C-3: `RepositoryConfig::integration` is `canonical.rs:154`; `repository_error_code`'s match is `outcome.rs:42`; a second total match over `RepositoryErrorKind` is `src/repository/read/mod.rs:294`.
  - C-4: `result_codes!` is invoked at `results.rs:544`, `publication_off` its last arm (:695); `collaboration_exits.rs:1023` is `fn c5_union`, :21 `const AUDIT`; the audit's C5 bindings table is `docs/research/wave-03-api-audit.md:613` (11 rows, :615-625).
  - C-5: `cli_environment` is `tests/support/cli.rs:87`, setting `HOME`, the XDG and Windows directories and `GIT_CONFIG_GLOBAL` at :106-123 and removing every `GIT_*`, `SSH_*`, `GCM_*` variable (:93-101); `open_at` delegates to `open_at_with_registry_observer` (:5733, `create_dir_all` :5737).
  - C-6: the git2 calls exist (`patch.rs:101`, :216; `diff.rs:871`; `build.rs:756`) and are unused; the manifest lines are `Cargo.toml:16,21,37`.
  - C-7: `TicketFilter::matches(&self, item: &StoredItem, state: ClosureState, graph: &TicketGraph)` is `items.rs:183`: Cycle 06 needs more than a wrapper (recorded for the Cycle 06 note at closure).
  - C-8: `is_owned_key` is `manyhands::canonical::metadata::is_owned_key`.
  - C-9: `OperationAction` is `read/dto.rs:942`; `operation_from_name` (:3822) and `local_action` (`status.rs:238`) end in `_ => None`, so a missing arm shows only in tests.
  - C-10: the `remote select` limit test is at `tests/mutation_replay/remotes.rs:1402`.
  - C-11: the contract's sentence on `--input` verbs is `cli-contract.md:139-141`.
  - C-12: `DESIGN` is `catalog_tests.rs:6`, its C5 list from :95.
  - C-13: the message list is `result_code_messages_are_fixed` (`results_tests.rs:160`).
  - C-14: `outcome_tests.rs` `KINDS` (:14, 41 rows) and `kind_count` (:163, `=> 41` at :207), test `every_repository_error_kind_has_its_code` (:211): both 41s become 43.
  - C-15: `ACTION_WORDS`'s test is `state_copy_table` (`src/desktop/model/activity_tests/states_copy.rs:19`, 24 rows, `words.len() == OperationAction::ALL.len()` at :152), in the `manyhands` binary.
  - C-16: E-26's other sites are `status_tests.rs:84` and :313 (E-28).
- Step 4 (sweep): the full report is the workspace's `task-0-sweep.md`. Beyond E-1 to E-26 it found edits to existing tests (E-27 to E-29 below), new files the plan implies but does not list (the four `tests/fixtures/cli_input_v1/` examples and their input schemas, needed by `inventory.rs:530` and `input_schemas.rs:518`, Task 7), the schema enum order (ruling 0-6), and the production matches the compiler forces: `LocalStep` at `recovery.rs:1938`, :1998 and `repository.rs:4725`; abandon's `Writes` at `abandon.rs:230` and :364-394; the recorded effects in `bind/mod.rs:1143-1285`; `MutationDataDto` at `dto.rs:3490`; `read/mod.rs:294`. New failure points break no test; the desktop has no total match over the new enums beyond `ACTION_WORDS`.
- Pre-flight scan: the table is the workspace's `preflight.md`; every pair is consistent apart from rulings 0-2, 0-4 to 0-6.

### Task 1

- Commits `6509a3d7` (reading at a tip, the workflow, problems, digests) and `826ecdcd` (fix round 1). Implementer `cycle-implementer` (Sonnet 5.5). Tests, each red first against a stub (the parse-failure row added in the fix round pins behaviour that already worked): `factory::read_tests::a_tip_without_a_factory_directory_has_no_set`, `factory::read_tests::only_regular_utf8_files_within_the_limit_are_read`, `factory::workflow_tests::every_workflow_row_parses_or_names_its_problem`, `factory::workflow_tests::every_fault_in_a_file_is_reported`, plus the RFC example, digest, reservations and problem-code tests: 8 passed by exact name. Static gates clean.
- Review (Sonnet): spec ✅, quality approved, 7 Minor. Fix round 1 took four (the blob's size from the object header before loading it, duplicate queue names after an invalid owner, no panic path, a parse-failure row); scoped re-review: 4/4 addressed.
- Deferred minors: an invalid status entry can add `unknown_status` noise in an already invalid file; tests `include_str!` the RFC's example blocks, so D-3 keeps them stable.

### Task 2

- Commit `cc3c4018` (agents, `take`, prompt templates, cross-references; agent files' read problems moved onto `AgentEntry`, ruling 1-1; `workflow_missing` emitted). Tests red first, then green by exact name: `factory::agent_tests::every_agent_row_parses_or_names_its_problem` (about 75 rows), `factory::agent_tests::an_alternative_is_a_ready_open_ticket_filter`, `factory::agent_tests::agents_are_not_checked_against_a_workflow_that_does_not_parse`, `factory::prompt_tests::placeholders_render_and_refuse` (25 rows); Task 1's read test updated (a test this Cycle wrote, no E-number).
- Review (Sonnet): spec ✅, quality approved, 4 Minor, deferred: a long unknown `{…}` span as a problem key; an empty status string caught only when checked; `changed_since` resolving against invalid agent stems; the RFC example blocks again.

### Task 3

- Commits `7ff32f45` (URLs, definition sets, governance; `comparable_url` replaced by `RepositoryUrl::parse`, ruling 1-4), `30e2db02` and `f3c9398c` (fix rounds 1 and 2). Tests red first, then green by exact name: `factory::url_tests::both_forms_normalise_alike` (16 rows), `factory::governance_tests::every_coverage_row_governs_as_designed` (34 rows), `repository::read::factory::tests::definition_sets_read_each_registration_at_its_tip` (14 registrations, both tips).
- Review (Opus): spec ❌, 2 Critical (a factory directory with no definition file counted as a set; a pulled configuration change could take a hub's URL and with it its approved coverage), 1 Important (a never-fetched clone of a hub contested a fetched one), 5 Minor. Two fix rounds under rulings 3-4 to 3-7; scoped re-review (Opus): 9/9 addressed, no new Critical or Important.
- Deferred minors: an `unmatched_url` problem may name a joined root rather than the one whose workflow was read; `definition_sets`' doc comment and design Part B still say the published tip gives the URL (ruling 3-4 amends them at review-ready); an `Err` registration reads `tip_exists` false; `publication_remote_required` also stands for a missing or unparsable remote; the governance test's code helper mirrors the rule.

### Task 4

- Commits `07a37780` (the store, waiting, approved coverage, diffs), `e69964c9` and `0cc2b22a` (fix rounds 1 and 2). Tests red first, then green by exact name: 13 store and diff tests, among them `factory::store_tests::a_changed_digest_waits_until_approved`, `one_version_per_file_and_a_revert_waits`, `absent_files_and_missing_stores`, `the_store_is_private_and_migrates_once`, `approved_coverage_reads_each_approved_workflow_s_serves`, `a_batch_of_approvals_is_one_transaction`, `an_approval_expects_the_row_it_was_reviewed_against`, `an_approval_records_only_the_content_that_was_reviewed`, `a_row_whose_digest_is_not_its_content_s_is_corrupt`, and `factory::diff_tests::a_diff_shows_the_change_with_context`.
- Review (Sonnet): spec ✅, 3 Important (an approval's digest unchecked against its content; no compare-and-set; a failed diff came back empty). Fix round 1 added the digest check, a required expected prior state checked inside the transaction (`FactoryStoreError::Conflict`), and diffs that fail loudly; its re-review found 1 new Important (nothing tied an approval to the reviewed digest), fixed in round 2 with a required `reviewed` digest, with stored sources and digests checked on every read.
- Fix round 3 (`5baca7df`): a stored source reads back whatever `parse` produces (a path may hold spaces). Scoped re-reviews after each round: all findings addressed.
- Deferred minors: an added empty file shows an empty diff; `open_existing` opens read-write; the `-wal`/`-shm` modes are not pinned; `Conflict` compares hex text; no row for a whitespace-only stored path.

### Task 5

- Commits `fdcac4cf` (the pure writer; `toml_edit = "0.22"` direct, `Cargo.lock` gaining one line in the root package's list) and `286ae893` (fix round 1). Test `factory::write_tests::every_write_produces_its_bytes_or_refusal`, about 50 rows, red against two stubs and after the fix round 20 more rows red with the new checks disabled; green by exact name. Queue edits are byte-offset text edits from `toml_edit`'s spans (keeping CRLF and every other byte), verified by the review against `toml_edit` 0.22.27's span source.
- Review (Sonnet): spec ❌ only on rulings 5-1 and 5-2, plus an unvalidated agent name in `definition_path` (a path escape). Fix round 1: both rulings; name, queue and owner form checks before any write (`definition_path` returns `Result`); an empty base without leading blank lines; a queue table with a sub-table or other key refused; four more rows. Scoped re-review: 6/6 addressed.
- Deferred minors: a comment after the last queue's owner ends up below an appended table (pinned); a whitespace-only base still gets a leading blank line; form checks precede the base, so a bad queue name with no workflow answers `invalid_input`.

### Task 6, phase 6a and the design checkpoint

- Commit `93d6b16d` (ruling 6-1): seven test targets in `src/repository/definition_write_tests.rs`, each red by exact name against a stub (20 refusal rows, 16 stopped-write rows, 9 approval rows); the named edits E-9, E-19, E-20, E-21, E-23, E-25, E-26 and E-28 made and green (the desktop test under `--bin manyhands --features desktop-test-support`); fmt and clippy clean. Four libgit2 behaviours probed in a throwaway test (removed): `TreeUpdateBuilder` creates missing parent trees; a commit on a stale parent fails with `ErrorCode::Modified`; a forced one-path `checkout_tree` writes only that path's file and index entry; `status_file` reads a CRLF file as modified under autocrlf while `Index::add_path` hashes it as the LF blob.
- Checkpoint review (Opus): "approve with changes". The mechanism meets W2, W3, W6, W7, W9 and W10 as proposed; W1, W4 and W5 need the changes below; no required outcome changes.

## Rulings made in execution

- Ruling 0-1: the plan's exact-name paths use the source's modules: `catalog::tests` (not `catalog_tests`), `results::tests`, `repository::read::status::tests`, `repository::mutation::outcome::tests`, `repository::recovery::abandoned_row_tests` (the step-name pin), and `desktop::model::activity::tests::states::copy::state_copy_table` under `--bin manyhands` — what the code declares — cost if wrong: a run of zero tests, which the plan's rule catches.
- Ruling 0-2: an agent's body and `factory approve`'s diffs are printed line by line through `field` (`src/bin/manyhands-cli/render.rs:245`, which escapes every control character, newlines included), so a multi-line text keeps its lines and no control character reaches the terminal — the design's "Escaping" names no function — cost if wrong: a renderer change.
- Ruling 0-3: the audit's C5 bindings table gains the four writes (design R-38), although `context cleanup` stayed out of it (`wave-03-api-audit.md:148`): the new code then enters the C5 union the exit tables account for. The rows' `Count` values are computed in Task 7 from the codes each write answers — cost if wrong: four audit rows to remove.
- Ruling 0-4: Task 5 defines `pub struct TakeInput`, one `take` alternative's conditions as the JSON input carries them (each condition an `Option`, `metadata` as `{key, value}` pairs), which `apply_definition_write` writes as the YAML mapping of design Part A; the plan uses the type without defining it — cost if wrong: a rename.
- Ruling 0-5: the write's data is a new `MutationDataDto::DefinitionWrite` variant, with its stored-data arm in `dto.rs`; the seven total test-support matches it forces are E-29 — the design names the schema, not the variant — cost if wrong: none.
- Ruling 0-6: `write_definition` is placed last among the local actions in `OperationAction::ALL`, right after `ContextSyncLocal` (E-26), and in that position in the four operation schemas' enumerations, which compare the lists in order; `pull_request_mode` is placed last in both `code` enumerations, keeping the SSH harness's `ResultCode::ALL` indices — cost if wrong: reordered enumerations.
- Ruling 0-7: "the most capable model" is Opus 5.5 — used for this role in earlier Cycles — cost if wrong: a re-run.
- Ruling 0-8: AGENTS.md's Testing Strategy and the plan's Global Constraints govern over the SDD template's "full suite before committing": exact-name tests between steps, the tiers once at Task 12 — cost if wrong: none.
- Ruling 1-1: a workflow's read problems sit in `workflow: Some(Err(..))`; each agent file's are on its `AgentEntry` (Task 2) — every problem of a file on that file — cost: none.
- Ruling 1-2: `duplicate_close` falls on the later status in byte order, and a `close` refused as `close_on_reserved` does not count as the one `close` — the design is silent — cost: another status named in the problem.
- Ruling 1-3: membership checks against `statuses` are skipped when no status is valid — no cascades — cost: none.
- Ruling 1-4: one URL normalisation: Task 3's `RepositoryUrl::parse` replaced Task 1's private copy — cost: none.
- Ruling 1-5: four Minor review findings of Task 1 were fixed while the implementer's context was warm, with a scoped re-review — they touched oversized blobs and R-33 — cost: one small round.
- Ruling 2-1: `DefinitionSet::is_valid` means the workflow parses and no invalidating set-level problem; a set without a workflow is invalid. Ruling 2-2: an empty `take[i]` mapping is `empty_list`. Ruling 2-3: `conflicting_conditions` is reported at `take[i].no_assignee`. Ruling 2-4: `PromptTemplate::parse` leaves a problem's `path` empty and the agent pass fills it — choices inside design Part A — cost: none.
- Ruling 3-1: a registration's primary branch comes from the index's stored configuration, and one with none reads as unreadable — fails closed under decision 9 — cost: one misregistered clone pauses the rest.
- Ruling 3-2: `RepositoryGovernance.sources` names each source by its first root in byte order; the members are kept on the source for the reads' `covers` — cost: none.
- Ruling 3-3: a clone of a hub with no set and approvals, beside a clone with a set, is one source (ruling 3-5); clones whose files differ, or whose files were not all read, conflict — decision 11, failing closed — cost: a stale clone pauses what the hub serves until it is fetched.
- Ruling 3-4: a registration's URL is the fetch URL of the remote named by the configuration at its local primary (the one whose tracking ref `Published` reads), for both tips; the tip's configuration gives only the mode. Where approvals are given, a registration with a configuration and no URL is `unreadable` — a pulled configuration change must not remove a hub's approved coverage by removing its URL (decisions 13 and 15; review of Task 3, Critical) — cost: a misconfigured factory clone pauses the factory, as decision 9 accepts. Cycle 06 obligation: check each clone's URL against `factory.toml`. Design Part B's sentence on the published tip's configuration is amended at review-ready.
- Ruling 3-5: a registration with an approved workflow (not a removal) and no set merges into its URL's source when another registration of that URL has a set, and otherwise forms one source covering by the approved `serves`; agent approvals alone make no source — a never-fetched clone must not pause what its hub serves (review of Task 3, Important) — cost: none found.
- Ruling 3-6: `RegisteredSet.tip_exists` tells a registration with no published primary from one whose tip has no factory directory; Task 10 lists the former as unread and never offers its approvals as removals — cost: one field.
- Ruling 3-7: a registration with a pending enable setup (no configuration) has no set and is not `unreadable` under ruling 3-4 (`RegisteredSet.has_configuration`) — a clone mid-setup must not pause the factory — cost: none found.
- Ruling 3-8: an approved-only registration joins its URL's set-source as a member, and a member in pull-request mode suppresses only the tip's unapproved additions to `serves`, never the approved coverage — decision 15 — cost: none.
- Ruling 3-9: a joined no-set clone counts in the pull-request check, so a stale pull-request clone stops the tip from adding coverage until approved — consistent with R-43 — cost: an unapproved addition waits.
- Ruling 4-1: a removal's token hashes the approved digest's 64-character hex text, so anyone can recompute it from the listing — the design names no form — cost: a token format change before release.
- Ruling 4-2: every approval names the digest that was reviewed and the stored state it expects to replace, both checked inside one immediate transaction (`FactoryStoreError::Conflict`); stored digests and sources are checked on every read (`Corrupt`); a failed diff is an error, never an empty diff (review of Task 4, three Important and one more in its re-review) — no approval can record content nobody reviewed — cost: callers in Tasks 6 and 10 pass the reviewed digest and the prior state.

- Ruling 5-1: `agent save` over a base whose front matter has keys the writer does not know refuses with `invalid_input`, as an unparsable base does (R-36), so no text the person wrote disappears silently — cost: one hand edit.
- Ruling 5-2: duplicate keys among a `take` alternative's `metadata` pairs refuse with `invalid_input` — cost: none.
- Ruling 5-3: queue edits are byte-offset text edits from `toml_edit`'s spans — they keep CRLF and every other byte, which a re-render did not — cost: none, verified by the review.
- Ruling 5-4: the writer refuses, before any write, an agent name that is not `^[a-z][a-z0-9-]{0,63}$` (so no path can leave `agents/`), a queue name failing `is_valid_queue` and an owner failing `is_valid_identity` — the review found the path built from an unvalidated name — cost: none.
- Ruling 6-1: Task 6 runs in two phases with the same implementer: 6a writes the tests with compiling stubs, records their red runs, commits them and writes the proposed mechanism; an Opus checker reviews it; 6b implements — as Cycle 03's Task 3 did — cost: one intermediate commit whose new tests fail.
- Ruling 6-2 (checkpoint Q1): the tip C read under the lease must equal the request's acceptance position, or the first run answers `external_change` with nothing written, so W2 and W3 are told apart from Git alone (R-47). A private intent ref was rejected: a durable write outside the registry that abandon would leave behind — cost: R-39's cost widened to a primary moved by `repo sync`, a close, a promote or another write while the request waited for the lease; the request is sent again.
- Ruling 6-3 (checkpoint Q2): each definition commit carries a `Manyhands-Operation: <operation id>` trailer, which a retry uses to find its own commit; R-22 is amended (D-1 states it) — cost: one machine-readable line per definition commit.
- Ruling 6-4 (Q3): `DefinitionIntent` is a checkpoint and not authoritative; `DefinitionCommitted` is authoritative by step, as `PublicationCommitted` is, and its state is in neither `HAND_OFF_STATES` nor `OWING_STATES`, so `operation resume` answers `original_request_required` until the hand-off begins (decision 14) — cost: none.
- Ruling 6-5 (Q4, Q5): `DefinitionWriteRequest.accepted_at: git2::Oid` (the boundary's `Position.base_oid`) and `DefinitionWriteOutcome.discovery_pending`; existing error kinds `OccupiedItemPath`, `InvalidItemSource` and `DirtyWorktree` are reused, with messages that say "definition"; only `PathNotFound` is new — cost: none.
- Ruling 6-6 (Q6): a definition path that is a symbolic link, an executable file or a tree answers `occupied_path`; a configured factory directory not on disk gives `not_applicable`; step 12 leaves the index entry and file when the tip's blob at the path is no longer the write's. Known limits, for the documents at review-ready: a reset of the primary to exactly the acceptance tip after the commit makes the retry commit again; an approval recorded before its commit was reset away stays in the store, and the tip's file then waits — cost: as stated.
- Ruling 6-7 (Q7): a new failure point `AfterDefinitionCommitted` (after step 11, before step 12) and a W5 row through it — cost: one variant, one row.
- Ruling 6-8 (checkpoint finding 1): a definite refusal while the operation row has no step yet discards the row explicitly, as `set_publication_remote_recorded` completes its lifecycle before each refusal, so a refused W1 retry holds nothing — cost: none.
- Ruling 6-9 (finding 2): the retry finds its own commit by walking HEAD's history down to the acceptance tip (as `range_of` does) and selecting by the trailer; exactly one match is shape-checked against its first parent (one change, at the path, to the blob the writer produces from the base); more than one match, or a failed shape check, answers `recovery_required` naming the operation (finding 10), so abandon is offered rather than an endless `external_change` — cost: none.
- Ruling 6-10 (finding 3; amends R-25): once `DefinitionCommitted` is journalled, and for a completed row, the approval is only read, never written: `recorded` when the row holds the written digest, otherwise `waiting`, `not_applicable` or `unrecorded` as the store and URL allow. At `DefinitionIntent` with the own commit found, the transaction is skipped when the row was approved by `factory approve` later than the operation began, and the answer is read from it. So a retry never overwrites a later decision of the owner's — cost: none.
- Ruling 6-11 (findings 4 to 9, 12, 13): the W4-after-approval row retries on a later clock and asserts `approved_at` unchanged; rows for the first-run refusal on a moved tip and on an invalid configuration committed after acceptance; a re-entered `waiting` answer; step 12 re-checks that HEAD is the primary and skips otherwise; step 3 compares the file's mode too; K-8 rows for a parent that is a file in the index or the working tree, an untracked file at the path for `agent add`, and a removal row with `queue save`; `pending_operations()` and the approval asserted in the `already_applied` and W6 rows; `agent save` of an absent base answers `path_not_found` before the observation; a code comment that step 3's hashing leaves an unreachable blob — cost: none.
- Ruling 6-12 (finding 14, for Task 7): the binding returns a final settlement for the refusals that end the operation (W3, W7, the first-run refusal), as `finished_when_superseded` does, so K-8's "kept" record holds — cost: none.

## Test edits applied

Named at Task 0 under the owner's test-edit approval, beyond E-1 to E-26:

- E-27 (Task 10): `tests/cli/skills.rs` (about :475), the loop that classifies the verbs `AUTONOMY` must hold gains `factory approve` beside `request cancel`, so decision 8's exception is pinned (`AUTONOMY` alone is not forced).
- E-28 (Task 6): `src/repository/read/status_tests.rs:84` (`ALL[17..]` to `ALL[18..]`), :313 (`ALL[..17]` to `ALL[..18]`) and the operation list near :226 gain `write_definition`, with E-26.
- E-29 (Task 7): the seven total matches over `MutationDataDto` in test support, `tests/support/mutation.rs` (six functions) and `tests/support/repair.rs:333`, gain the `DefinitionWrite` arm (ruling 0-5).

## Gate runs

## Review and closure
