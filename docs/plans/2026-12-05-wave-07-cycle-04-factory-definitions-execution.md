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

## Rulings made in execution

- Ruling 0-1: the plan's exact-name paths use the source's modules: `catalog::tests` (not `catalog_tests`), `results::tests`, `repository::read::status::tests`, `repository::mutation::outcome::tests`, `repository::recovery::abandoned_row_tests` (the step-name pin), and `desktop::model::activity::tests::states::copy::state_copy_table` under `--bin manyhands` — what the code declares — cost if wrong: a run of zero tests, which the plan's rule catches.
- Ruling 0-2: an agent's body and `factory approve`'s diffs are printed line by line through `field` (`src/bin/manyhands-cli/render.rs:245`, which escapes every control character, newlines included), so a multi-line text keeps its lines and no control character reaches the terminal — the design's "Escaping" names no function — cost if wrong: a renderer change.
- Ruling 0-3: the audit's C5 bindings table gains the four writes (design R-38), although `context cleanup` stayed out of it (`wave-03-api-audit.md:148`): the new code then enters the C5 union the exit tables account for. The rows' `Count` values are computed in Task 7 from the codes each write answers — cost if wrong: four audit rows to remove.
- Ruling 0-4: Task 5 defines `pub struct TakeInput`, one `take` alternative's conditions as the JSON input carries them (each condition an `Option`, `metadata` as `{key, value}` pairs), which `apply_definition_write` writes as the YAML mapping of design Part A; the plan uses the type without defining it — cost if wrong: a rename.
- Ruling 0-5: the write's data is a new `MutationDataDto::DefinitionWrite` variant, with its stored-data arm in `dto.rs`; the seven total test-support matches it forces are E-29 — the design names the schema, not the variant — cost if wrong: none.
- Ruling 0-6: `write_definition` is placed last among the local actions in `OperationAction::ALL`, right after `ContextSyncLocal` (E-26), and in that position in the four operation schemas' enumerations, which compare the lists in order; `pull_request_mode` is placed last in both `code` enumerations, keeping the SSH harness's `ResultCode::ALL` indices — cost if wrong: reordered enumerations.
- Ruling 0-7: "the most capable model" is Opus 5.5 — used for this role in earlier Cycles — cost if wrong: a re-run.
- Ruling 0-8: AGENTS.md's Testing Strategy and the plan's Global Constraints govern over the SDD template's "full suite before committing": exact-name tests between steps, the tiers once at Task 12 — cost if wrong: none.

## Test edits applied

Named at Task 0 under the owner's test-edit approval, beyond E-1 to E-26:

- E-27 (Task 10): `tests/cli/skills.rs` (about :475), the loop that classifies the verbs `AUTONOMY` must hold gains `factory approve` beside `request cancel`, so decision 8's exception is pinned (`AUTONOMY` alone is not forced).
- E-28 (Task 6): `src/repository/read/status_tests.rs:84` (`ALL[17..]` to `ALL[18..]`), :313 (`ALL[..17]` to `ALL[..18]`) and the operation list near :226 gain `write_definition`, with E-26.
- E-29 (Task 7): the seven total matches over `MutationDataDto` in test support, `tests/support/mutation.rs` (six functions) and `tests/support/repair.rs:333`, gain the `DefinitionWrite` arm (ruling 0-5).

## Gate runs

## Review and closure
