---
id: 01M945PH05C73TJBRCYTXQCH6Z
title: 'Wave 07 Cycle 04 Implementation Plan: Factory Definitions'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 04 Implementation Plan: Factory Definitions

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Parse and validate `.manyhands/factory/workflow.toml` and `agents/<name>.md` at a branch tip, work out which definition set governs each registered repository, give people `agent add|save|list|show|check`, `queue add|save|list|show` and `factory approve`, and keep one approved version per definition file in the factory's own store.

**Architecture:** A library module, `src/factory/`, holds the types, the parsing and validation, URL normalisation, governance, the store and the diff (design Parts A to C and G). Four commands of the mutation boundary share one binding and one journalled domain step that commits one file to the primary, with approval by write after the commit (Part D). Reads are `RepositoryService` methods (Part E). `factory approve` is a CLI verb outside the mutation boundary that opens the factory's own data directory and store (Part F).

**Tech Stack:** Rust, `git2`, `toml` and `toml_edit` 0.22 (already in the lock), `serde_yaml`, `rusqlite`, `blake3`, the CLI catalog; no SSH case.

**Spec:** [Cycle 04 design](2026-12-05-wave-07-cycle-04-factory-definitions-design.md) (revision 4), under the [Cycle document](../Cycles/wave-07-cycle-04-factory-definitions.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved** by the owner on 2026-12-05, at revision 4, not independently reviewed (Cycle document decision 16). Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for Task 6's design checkpoint and the final review. Implementation: **review-ready** (2026-12-06): Tasks 0 to 12 and Task 12a (Cycle document decision 17) done; the execution ledger (`docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-execution.md` on the ticket branch) records each task's commits and review, the rulings made in execution, E-27 to E-30 and the gate runs. Revision 2 split the write into Tasks 5, 6 and 7; revision 3 added the write's required outcomes (decision 12) and coverage that only grows without approval (decision 13); revision 4 restates the write's recovery as required outcomes W1 to W10 whose mechanism Task 6's design checkpoint decides, with no registry migration (decisions 14 and 15). The named edits are E-1 to E-26.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits, authorized implementation and chosen the execution method. Task 0 does not start before that. Met on 2026-12-05 (decision 16).

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM397WJBTKNPQ4TMS3ZZ5` on `manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, with one exception: Task 5's `devenv shell -- cargo add toml_edit@0.22`, which changes only the root package's entry in `Cargo.lock` (design F-11) and is committed with `Cargo.toml`. One cargo command at a time on this machine (memory pressure ends the whole session). Cycle 02 (vh-s86v0) may build in another session: message it before any cargo command, and wait when it says it is building. Desktop tests run under `--bin manyhands` with `--features desktop-test-support`, on their own.

**Registry and data.** Never run this branch's CLI or library against the owner's registry, data directory or factory directory. Any run outside `cargo test` uses an isolated `HOME`, `MANYHANDS_DATA_DIR`, `MANYHANDS_FACTORY_DIR` and `GIT_CONFIG_GLOBAL` under a temporary root. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <module path>::<test> -- --exact`, or `--test <target> <module>::<test> -- --exact` (the `cli` target's modules are named in `tests/cli.rs`, so `inventory::…`, `skills::…`, `factory::…`). A test whose golden or fixture the step rewrote counts as changed. Task 0 confirms every module path this plan names, and the ledger records any correction. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a single test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- This plan adds no SSH case. `tests/mutation_remote.rs` reads the shared `HOMES` table, so it compiles against E-11's edit; it is never run between steps, and runs in Task 12's SSH tier. `remote select` and its configuration helpers are not changed (design R-20), so `cli_remote` is not selected.
- Each new test sits at the cheapest layer that catches its regression (design Testing): library tables first, then the boundary's conformance rows and goldens, then the `cli` target.
- The fast tier and the SSH tier run once, in Task 12; after a fix wave, only the targets whose code or tests changed run again.
- No real waits: no test sleeps; clocks are injected.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger with the stub's description. A table test's rows are each shown red, by one run per stub where one stub cannot fail them all.

**Test edits.** The design's named edits E-1 to E-26, and those Task 0's sweep or a later task finds, under the owner's test-edit approval: each logged in the ledger as E-27 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner. A golden rewrite is logged with its diff's summary; a rewrite of an existing golden beyond the help goldens (E-7) stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests of the named edits it makes. A private item lands in the task that first calls it from production code; a public method of a public type may land earlier, since the dead-code lint does not reach it. An enum value's total matches get arms in the task that adds it; a schema and its pins land with its first golden; the new code lands with its golden; a new verb lands with its taxonomy row in the CLI contract, its `autonomy.md` cell in both skill trees when `AUTONOMY` lists it, its `DATA` entry, the counts and the help goldens.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Tasks 6 and 12, and whenever main moves; Cycle 02 (vh-s86v0) may land meanwhile, and its merge is resolved by keeping both sides' rows and counts, with `clippy --all-targets` run first to find a semantic break. Never rebase.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 12, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-r0fxr after Tasks 0, 4, 7, 9 and 11, at Task 6's design checkpoint (before Task 7), and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs, the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM397WJBTKNPQ4TMS3ZZ5 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **Approval never covers content nobody reviewed.** A write over a waiting file records nothing (decision 2), including a base present with no approval at all; a revert to an older approved version waits (decision 1); `factory approve --digest` approves only files whose content has that digest. Task 4's `one_version_per_file_and_a_revert_waits`, Task 6's `a_write_over_a_waiting_file_approves_nothing` and Task 10's `factory_approve_by_digest_and_its_refusals` pin them; the final review is asked to attack them.
- **A write commits one file and nothing else.** Another path's staged or unstaged change stays where it was, the commit's tree differs from its parent's in exactly the one path, and the Git index changes in that one entry. Task 6's `the_commit_holds_only_the_written_path` pins it.
- **A definition that looks valid but is not.** A misspelled key, a scalar where a list belongs, `readiness: blocked`, an empty list, `close` on the approval status or on two statuses, a symlinked or executable file: each is a problem, and several in one file are all reported. Tasks 1 and 2's tables, one row each.
- **Two spellings of one URL, and governance that cannot be read.** `ssh://git@Host:22/org/repo.git/` and `git@host:org/repo` govern the same registration; a hub contests a repository's own set; an unreadable registration marks the others incomplete (decision 9). Task 3's tables.
- **A stopped write finishes, and coverage only grows.** Every required outcome W1 to W10 (decisions 12 and 14) is a test row in Task 6 or Task 7; a hub's coverage survives the deletion, breakage or mode change of its definitions where approvals are read (decisions 13 and 15), Task 3's rows.
- **A repository with no definitions and no hub is unchanged.** No `.manyhands/factory/`, no covering hub and no approvals mean no set, governance `none`, an empty agent list and nothing waiting, and every existing test passes without edits beyond the named ones.

---

## File Map And Dependency Order

| File | Change | Task |
| --- | --- | --- |
| `src/lib.rs` | `pub mod factory;` | 1 |
| `src/factory/mod.rs`, `read.rs`, `workflow.rs`, `problems.rs`, `digest.rs` (+ `_tests.rs`) | reading at a tip, the workflow, problems, digests | 1 |
| `src/factory/agent.rs`, `take.rs`, `prompt.rs` (+ `_tests.rs`) | agents, `take`, prompts, cross-references | 2 |
| `src/factory/url.rs`, `governance.rs` (+ `_tests.rs`); `src/repository/read/factory.rs` (`definition_sets`) | URLs, sets, governance | 3 |
| `src/factory/store.rs`, `diff.rs` (+ `_tests.rs`); `src/factory/mod.rs` (`default_factory_directory`) | the store, waiting, diffs | 4 |
| `Cargo.toml`, `Cargo.lock`; `src/factory/write.rs` (+ `write_tests.rs`) | the pure writer | 5 |
| `src/repository.rs` (`write_definition`, `write_definition_recorded`, `ensure_path_clean`, `one_path_tree`, `publish_path_index`, `with_factory_directory`, the refusal kinds); `src/repository/recovery.rs`; `src/repository/read/dto.rs`, `status.rs`; `src/repository/bridges/abandon.rs`; `src/repository/mutation/outcome.rs`; `schemas/v1/` operation schemas; `src/desktop/model/activity/copy/states.rs`; `src/repository/definition_write_tests.rs` | the write step and its operation | 6 |
| `src/repository/mutation/command.rs`, `mod.rs`, `bind/definition.rs`, `dto.rs`; `src/results.rs`; `src/bin/manyhands-cli.rs`, `catalog.rs`, `dispatch.rs`, `factory.rs`; `schemas/input/v1/`; `schemas/v1/definition_write.schema.json`, `envelope.schema.json`, `request.schema.json`; fixtures; `tests/support/`; `tests/cli/factory.rs`; `docs/research/wave-03-api-audit.md` (D-5) | the four writes, `pull_request_mode` | 7 |
| `src/repository/read/factory.rs`, `dto.rs`; `src/bin/manyhands-cli/factory.rs`, `human.rs`; `schemas/v1/agent_*`, `definition_problem`, `governance` | the agent reads | 8 |
| `src/repository/read/factory.rs`; `schemas/v1/queue_*`; desktop files only if Cycle 02 merged | the queue reads, the desktop read | 9 |
| `src/bin/manyhands-cli/factory.rs`, `startup.rs`; `src/results.rs` (a read envelope with `already_applied`); `schemas/v1/factory_approve.schema.json` | `factory approve`, `MANYHANDS_FACTORY_DIR` | 10 |
| `docs/RFC/cli-contract.md`, `canonical-content-and-comment-schema.md`, `implementation-queues.md`; `docs/PRD/implementation-queues.md`; `skills/`, `.agents/skills/` | the amendments (D-1 to D-4, D-6) | rows with each verb; the rest 11 |

Tasks run in order: 1 to 4 build the library; 5 needs 1 and 2; 6 needs 3, 4 and 5; 7 needs 6; 8 needs 3 and 7; 9 needs 8; 10 needs 3, 4 and 7; 11 and 12 last.

---

### Task 0: Baseline, References, Ledger

- [ ] **Step 1: Merge main.** In the worktree, `git fetch origin`, `git merge origin/main`, `git merge-base --is-ancestor origin/main HEAD`; record the base and the HEAD before and after. Push.
- [ ] **Step 2: Cycle 02's state.** Record whether vh-s86v0 has merged (`git log origin/main --oneline | grep 01M91AKXWABH7V40A19JQ0ZV8E`); it decides Task 9's desktop step. Tell the Cycle 02 session that Task 6 edits `ACTION_WORDS` (E-23).
- [ ] **Step 3: Check the citations.** Every file, line and name in design F-1 to F-17 and E-1 to E-26; record each correction in the ledger. Name the human escaping function (design Part E, "Escaping").
- [ ] **Step 4: Sweep for enumerating tests.** `grep -rn` over `src/` and `tests/` for `COMMANDS`, `catalog()`, `bound_commands`, `ResultCode::ALL`, `delivered_by`, `HOMES`, `DATA_ROOTS`, `CLI_CASES`, `contract_enumerations`, `NO_INPUT`, `AUTONOMY`, `OPEN_OBJECTS`, `OperationAction`, `LocalStep`, `RepositoryOperation::`, `schemas/v1`, `schemas/input/v1` and `read_dir`; list each test that would fail on a new verb, code, operation, step, schema or golden and is not E-1 to E-26, as E-27 onward. Confirm the `context cleanup` precedent R-38 names in `tests/cli/recovery_tables.rs`. Read `git show 83f365cd 0631cd02` for `tests/cli/exits.rs`, `tests/cli/collaboration_exits.rs`, `tests/cli/recovery_tables.rs` and the audit, to fix E-14's rows.
- [ ] **Step 5: Baseline build.** Message the Cycle 02 session, then `devenv shell -- cargo check --all-features --locked`. Record the result.
- [ ] **Step 6: Ledger.** Create `docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-execution.md` with sections "Baseline", "Task log", "Rulings made in execution", "Test edits applied", "Gate runs" and "Review and closure"; commit (`docs: Cycle 04 execution ledger`), push, and add the Task 0 ticket comment.

### Task 1: Reading At A Tip, The Workflow, Problems

**Files:** `src/lib.rs`; `src/factory/mod.rs`, `read.rs`, `workflow.rs`, `problems.rs`, `digest.rs`; tests `src/factory/read_tests.rs`, `workflow_tests.rs`.

**Interfaces:**
- Produces: `pub fn read_definition_set(repository: &git2::Repository, tip: git2::Oid) -> Result<Option<DefinitionSet>, git2::Error>`; `pub struct DefinitionFile { pub path: String, pub bytes: Option<Vec<u8>>, pub digest: Option<DefinitionDigest> }` (bytes and digest absent for a file not read); `pub struct DefinitionSet { pub workflow: Option<Result<Workflow, Vec<DefinitionProblem>>>, pub files: Vec<DefinitionFile>, pub problems: Vec<DefinitionProblem> }` (Task 2 adds `agents`); `pub struct Workflow { pub statuses: Vec<String>, pub approval: String, pub reserved_statuses: Vec<String>, pub reserved_fields: Vec<String>, pub serves: Vec<String>, pub queues: Vec<QueueDefinition>, pub actions: BTreeMap<String, Action> }` (`serves` as written; Task 3 normalises); `Workflow::is_reserved_status`, `is_reserved_field`, `action_for`, `close_status`; `pub fn parse_workflow(path: &str, text: &str) -> Result<Workflow, Vec<DefinitionProblem>>`; `pub struct DefinitionProblem { pub path: String, pub code: DefinitionProblemCode, pub key: Option<String> }`; `pub enum DefinitionProblemCode` with every code of design Part A's problem table, `as_str()` giving its snake-case text and `invalidates(self) -> bool`; `pub struct DefinitionDigest`, `DefinitionDigest::of(&[u8])`, `to_hex()`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::read_tests::a_tip_without_a_factory_directory_has_no_set`: a `git2` repository in a tempdir with one commit and no `.manyhands/factory` gives `Ok(None)`.
  - `factory::read_tests::only_regular_utf8_files_within_the_limit_are_read` (table): `workflow.toml` as mode `100755` gives `not_regular`; a symlink (mode `120000`, a blob holding the target) at `agents/a.md` gives `not_regular`; a 256 KiB + 1 byte file gives `too_large`; bytes `0xff 0xfe` give `not_utf8`; `.manyhands/factory/notes.txt` and `agents/x/y.md` give `unexpected_path` with `invalidates()` false; a regular `workflow.toml` is read with its digest's hex equal to `blake3::hash(bytes).to_hex()`. Trees are built with `git2::TreeBuilder::insert(name, oid, mode)`.
  - `factory::workflow_tests::every_workflow_row_parses_or_names_its_problem` (table, one row per line of design Part A's workflow table and each of its codes, plus: an unknown top-level key, an unknown key in a `[[queue]]` table, `malformed_toml`, `close` on the approval status and on a `reserved_statuses` entry (`close_on_reserved`), `close` on two statuses (`duplicate_close`), `reserved_statuses` naming the approval status accepted, the RFC's example `workflow.toml` without `serves` parsed to the expected `Workflow`). Each row asserts the exact list of `(code, key)` pairs.
  - `factory::workflow_tests::every_fault_in_a_file_is_reported`: a workflow with an unknown key, a missing `approval` and an invalid queue owner gives all three problems, each with its key.
- [ ] **Step 2: Run them red.** Each by exact name, e.g. `devenv shell -- cargo test --all-features --locked --lib factory::read_tests::only_regular_utf8_files_within_the_limit_are_read -- --exact`: a compile failure, then a failure against a stub that returns `Ok(None)` and an empty `Workflow`; record both.
- [ ] **Step 3: Implement** `read.rs` (the tree walk under `.manyhands/factory`, `agents/` entries one level deep), `problems.rs`, `digest.rs`, and `workflow.rs` (`text.parse::<toml::Table>()`, then the key-by-key checks of design Part A and R-33).
- [ ] **Step 4: Run the four tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: read definitions at a tip and validate the workflow`; push.

### Task 2: Agents, `take`, Prompts And Cross-References

**Files:** `src/factory/agent.rs`, `take.rs`, `prompt.rs`; `src/factory/read.rs` (the set's agents and cross-references); tests `src/factory/agent_tests.rs`, `prompt_tests.rs`.

**Interfaces:**
- Consumes: Task 1; Cycle 01's `TicketFilter`, `PresenceFilter`, `ReadinessFilter`, `MetadataMatch`, `ClosureFilter`, `is_valid_queue`, `is_valid_identity`, `PRIORITY_MAX`, `is_owned_key`.
- Produces: `pub struct AgentDefinition { pub name: String, pub harness: String, pub model: Option<String>, pub may_set: Vec<String>, pub take: Vec<TakeAlternative>, pub prompt: PromptTemplate }`; `pub struct TakeAlternative { pub filter: TicketFilter, pub person_commented_since: bool, pub changed_since: Option<String> }`; `pub fn parse_agent(path: &str, text: &str) -> Result<AgentDefinition, Vec<DefinitionProblem>>` (before cross-references); `pub struct PromptTemplate`, `PromptTemplate::parse(&str) -> Result<PromptTemplate, Vec<DefinitionProblem>>`, `PromptTemplate::render(&self, &PromptValues) -> String`, `pub struct PromptValues { pub ticket: String, pub slug: String, pub title: String, pub repo: String, pub worktree: String, pub agent: String, pub worker: String }`; `DefinitionSet` gains `pub agents: Vec<AgentEntry>`, with `pub struct AgentEntry { pub name: String, pub path: String, pub parsed: Result<AgentDefinition, Vec<DefinitionProblem>>, pub checked: bool }`, and `DefinitionSet::is_valid(&self) -> bool`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::agent_tests::every_agent_row_parses_or_names_its_problem` (table): one row per line of design Part A's agent and `take` tables and each of their codes, plus: `manyhands_managed: true` gives `unknown_key`; an unknown condition `labels: [x]` gives `unknown_key` at `take[0].labels`; `status: open` (a scalar) gives `invalid_value`; `readiness: blocked` gives `invalid_value`; `assignee` with `no_assignee` gives `conflicting_conditions`; `metadata: {queue: x}` gives `owned_key`; `metadata: {cycle: 4}` and `{done: true}` give `MetadataMatch` values `Some("4")` and `Some("true")`, and `{x: [1]}` gives `invalid_value`; `changed_since: nobody` gives `unknown_agent`; `may_set: [merge_approved]` with `merge_approved` the approval status gives `reserved_status`; names `Reviewer`, `a_b`, `9a` and a 65-character name give `invalid_agent_name`; no front matter, front matter that is a YAML list and a blank body give `missing_front_matter`, `malformed_front_matter` and `blank_prompt`; two faults in one file give both.
  - `factory::agent_tests::an_alternative_is_a_ready_open_ticket_filter`: the RFC's first agent's first alternative becomes `TicketFilter { queue: PresenceFilter::AnyOf(vec!["implementation".into()]), status: vec!["open".into(), "implementing".into(), "changes_requested".into()], readiness: Some(ReadinessFilter::Ready), closure: ClosureFilter::Open, ..Default::default() }` with `person_commented_since` false; its second alternative has `person_commented_since` true.
  - `factory::agent_tests::agents_are_not_checked_against_a_workflow_that_does_not_parse`: a set with a malformed `workflow.toml` and an agent naming an unknown status gives the agent `checked` false and no `unknown_status`, and `is_valid()` false; a set with agents and no workflow has `workflow_missing` at `.manyhands/factory/agents`.
  - `factory::prompt_tests::placeholders_render_and_refuse` (table): every placeholder renders its value; `{{` and `}}` render one brace; `{nope}`, a lone `{`, a lone `}` and `{ticket` give `invalid_placeholder` with the text in `key`.
- [ ] **Step 2: Run each red** by exact name, against stubs (a parser returning a fixed definition; a renderer returning the template); record.
- [ ] **Step 3: Implement** `agent.rs` (a copy of the front-matter split rule, design R-1; the front matter as a `serde_yaml::Mapping`, checked key by key, R-33), `take.rs`, `prompt.rs`, and the set's cross-reference pass in `read.rs`.
- [ ] **Step 4: Run the four tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: agents, take and prompt templates`; push.

### Task 3: URLs, Sets And Governance

**Files:** `src/factory/url.rs`, `governance.rs` (+ `url_tests.rs`, `governance_tests.rs`); `src/repository/read/factory.rs` (new; `mod factory;` in `src/repository/read/mod.rs`).

**Interfaces:**
- Consumes: `manyhands::forge::parse`; Tasks 1 and 2.
- Produces: `pub struct RepositoryUrl` with `parse(&str) -> Option<RepositoryUrl>` and `as_str()`; `pub struct RegisteredSet { pub root: PathBuf, pub url: Option<RepositoryUrl>, pub pull_request: bool, pub set: Result<Option<DefinitionSet>, ResultCode> }`; `pub enum GovernanceState { None, Governed, Conflict, Unreadable }`; `pub struct RepositoryGovernance { pub root: PathBuf, pub state: GovernanceState, pub sources: Vec<PathBuf>, pub code: Option<ResultCode>, pub complete: bool }`; `pub struct Governance { pub repositories: Vec<RepositoryGovernance>, pub unreadable: Vec<PathBuf>, pub problems: Vec<DefinitionProblem> }`; `pub struct ApprovedCoverage` (each source's approved `serves`); `pub fn governance(sets: &[RegisteredSet], approved: Option<&ApprovedCoverage>) -> Governance`; `pub enum DefinitionTip { Local, Published }`; `RepositoryService::definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError>`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::url_tests::both_forms_normalise_alike` (table): `ssh://git@Host:22/org/repo.git/`, `ssh://Host/org/repo`, `git@host:org/repo.git` and `host:org/repo` all give `host/org/repo`; `ssh://host:2222/org/repo` gives `host:2222/org/repo`; `ssh://host/Org/Repo` keeps the path's case; `https://host/org/repo`, `file:///x`, `/srv/x` and `host:` give `None`.
  - `factory::governance_tests::every_coverage_row_governs_as_designed` (table over hand-built `RegisteredSet`s): no set gives `None`; an own set gives `Governed` by itself; a hub serving B gives B `Governed` by the hub; a hub and B's own set give B `Conflict` naming both; two hubs give `Conflict`; an invalid hub whose workflow parses still covers; a hub whose workflow is malformed covers only itself; a hub in pull-request mode covers only itself; a `serves` URL matching nothing gives `unmatched_url` at `serves[i]`; two registrations of a served repository with one URL are both covered by a hub serving it and do not contest each other's own sets; two registrations of a hub with one URL and identical files are one source (decision 11), and with different files make the served repository `Conflict`; an `Err(code)` set gives `Unreadable` with the code, covers nothing, and leaves every other registration `complete` false with `unreadable` naming it (decision 9); two registrations of one URL without a hub, one with an own set and one without, are governed alike; two registrations without a URL never merge; a merged hub source with one registration in pull-request mode serves none; with `approved` given, a hub whose tip workflow is deleted, does not parse, or no longer lists B, whose whole `.manyhands/factory/` is deleted, or whose configuration turned to pull-request mode, still covers B by its approved `serves`, and a hub whose tip adds C covers C at once (decisions 13 and 15); with `None`, only the tip counts and a pull-request hub covers no other repository.
  - `repository::read::factory::tests::definition_sets_read_each_registration_at_its_tip` (registrations made as `src/repository/closure/test_support.rs:123-209` makes them, design F-13): one repository with a set committed on its primary and a different set at a hand-written `refs/remotes/origin/main`; `Local` reads the first and `Published` the second; a registration without the tracking ref has no set under `Published`; a registration's URL is its publication remote's, normalised; a configuration naming a remote the clone lacks, and a remote URL that does not parse, give no URL; a root removed after registration, and a configuration at the tip that does not parse, give `Err` for that registration only; a registration with a pending enable setup has no set, and one with a pending change setup keeps its set.
- [ ] **Step 2: Run each red** by exact name, against stubs; record.
- [ ] **Step 3: Implement** `url.rs`, `governance.rs` (design Part B's five steps), and `definition_sets` (over `list_repositories`; the URL from the configuration at the tip and the clone's remote; the mode from the configuration; the set from `read_definition_set`).
- [ ] **Step 4: Run the three tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: URLs, definition sets and governance`; push.

### Task 4: The Store, Waiting And Diffs

**Files:** `src/factory/store.rs`, `diff.rs` (+ `store_tests.rs`, `diff_tests.rs`); `src/factory/mod.rs` (`default_factory_directory`).

**Interfaces:**
- Produces: `pub fn default_factory_directory() -> Option<PathBuf>`; `pub struct FactoryStore` with `open_existing(dir: &Path) -> Result<Option<FactoryStore>, FactoryStoreError>`, `open_or_create(dir: &Path) -> Result<FactoryStore, FactoryStoreError>`, `approved(&self, source: &RepositoryUrl, path: &str) -> Result<Option<Approval>, FactoryStoreError>`, `approve(&self, source: &RepositoryUrl, path: &str, digest: &DefinitionDigest, content: &[u8], by: ApprovedBy, at: OffsetDateTime) -> Result<(), FactoryStoreError>`; `pub struct Approval { pub digest: DefinitionDigest, pub content: Vec<u8>, pub at: OffsetDateTime, pub by: ApprovedBy }`; `pub enum ApprovedBy { Write, Approve }`; `pub struct WaitingFile { pub source: RepositoryUrl, pub path: String, pub digest: DefinitionDigest, pub approved: Option<DefinitionDigest>, pub change: WaitingChange, pub diff: String }`; `pub fn waiting(store: Option<&FactoryStore>, source: &RepositoryUrl, files: &[DefinitionFile]) -> Result<Vec<WaitingFile>, FactoryStoreError>` (removals included); `pub fn approved_coverage(store: &FactoryStore) -> Result<ApprovedCoverage, FactoryStoreError>`; `pub fn unified_diff(path: &str, old: &[u8], new: &[u8]) -> String`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::store_tests::a_changed_digest_waits_until_approved`: a file approved at digest A; the tip at B waits with `approved` A and a diff; after `approve(B)` nothing waits.
  - `factory::store_tests::one_version_per_file_and_a_revert_waits` (decision 1): approve A, then B; the tip back at A waits with `approved` B.
  - `factory::store_tests::absent_files_and_missing_stores`: an approved file absent at the tip never waits; with no store every present file waits with `approved` none and a diff from empty; an approved `workflow.toml` absent at the tip waits as `removed`, with its removal token as digest (never equal to a file digest) and a diff to empty; after the removal is approved its row is kept with `removed` 1, the absent file waits for nothing, and the file present again waits as `added`; an approved agent file absent never waits; `open_existing` on an absent directory, and on a directory without `store.sqlite3`, is `Ok(None)` and creates nothing, and on a 0-byte `store.sqlite3` holds no approvals and migrates nothing; `open_or_create` on an absent directory fails and creates nothing, and on an existing store keeps its rows and its mode.
  - `factory::store_tests::the_store_is_private_and_migrates_once` (`#[cfg(unix)]`): the created file's mode has no group or other bits (`mode & 0o077 == 0`), whatever the umask, which the test does not change; opening it twice leaves one `store_migrations` row.
  - `factory::diff_tests::a_diff_shows_the_change_with_context`: `unified_diff("agents/a.md", b"a\nb\nc\n", b"a\nB\nc\n")` holds `--- a/agents/a.md`, `+++ b/agents/a.md`, `-b` and `+B`; from empty it holds every new line with `+`.
  - `factory::store_tests::approved_coverage_reads_each_approved_workflow_s_serves` (an approved removal contributes nothing).
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement** with `rusqlite` as the registry opens its file, the file pre-created with mode 0600 (design Part C, R-35); `default_factory_directory` per R-11.
- [ ] **Step 4: Run the six tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: the store, approvals and diffs`; push. Ticket comment (Tasks 1 to 4).

### Task 5: The Pure Writer

**Files:** `Cargo.toml`, `Cargo.lock`; `src/factory/write.rs` (+ `write_tests.rs`).

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces: `pub enum DefinitionWrite { AgentAdd(AgentFields), AgentSave { name: String, observation: String, patch: AgentPatch }, QueueAdd { name: String, owner: String }, QueueSave { name: String, owner: String } }`; `pub struct AgentFields { pub name: String, pub harness: String, pub model: Option<String>, pub may_set: Option<Vec<String>>, pub take: Vec<TakeInput>, pub body: String }`; `pub struct AgentPatch` (each member `Option`, `model` and `may_set` `Option<Option<…>>` for null); `pub enum WriteResult { Unchanged, Bytes(Vec<u8>) }`; `pub fn apply_definition_write(base: Option<&[u8]>, write: &DefinitionWrite) -> Result<WriteResult, DefinitionWriteRefusal>`; `pub fn definition_path(write: &DefinitionWrite) -> String`.

- [ ] **Step 1: Add the dependency.** `devenv shell -- cargo add toml_edit@0.22`; check that `git diff Cargo.lock` changes only the root package's dependency list.
- [ ] **Step 2: Write the failing test.** `factory::write_tests::every_write_produces_its_bytes_or_refusal` (table): `agent add` writes the canonical file (keys in R-24's order, then the body) and its output parses back to the same definition; `agent save` patches each field and clears `model` and `may_set` with null; `queue add` appends a `[[queue]]` table after the last one and keeps a `# comment` line and the other keys' order byte for byte; `queue save` changes one owner, keeping that line's trailing comment, and nothing else; `queue add` of the same name and owner gives `Unchanged`, with another owner `occupied_path`; `queue save` of an absent name gives `path_not_found`; `queue add` on `queue = [{name = "a", owner = "…"}]` gives `invalid_input`; `agent save` on a base whose front matter does not parse gives `invalid_input`; any write giving the same bytes gives `Unchanged`.
- [ ] **Step 3: Run it red** by exact name against a stub returning `Unchanged`; record.
- [ ] **Step 4: Implement** `write.rs` with `toml_edit` 0.22 for the queue writes.
- [ ] **Step 5: Run it green**, by exact name.
- [ ] **Step 6: Commit** `factory: the definition writer`; push.

### Task 6: The Write Step And Its Operation (test-first, design checkpoint)

**Files:** as the File Map's Task 6 row.

**Interfaces:**
- Consumes: Tasks 3, 4 and 5; `checked_out_branch`, `resolve_identity`, the lifecycle lease and journal of design F-6, F-16 and F-17.
- Produces: `RepositoryService::write_definition(&self, request: DefinitionWriteRequest) -> Result<DefinitionWriteOutcome, RepositoryError>` (the outer entry) and `write_definition_recorded`, meeting design Part D's required outcomes by the mechanism Step 4's checkpoint settles, with no registry migration (R-47); `pub struct DefinitionWriteRequest { pub root: PathBuf, pub write: DefinitionWrite, … }` (with the members `set_publication_remote`'s request has); `pub struct DefinitionWriteOutcome { pub path: String, pub name: String, pub source: Option<RepositoryUrl>, pub change: Option<Change>, pub digest: DefinitionDigest, pub approval: Option<ApprovalByWrite>, pub commit_oid: Option<git2::Oid> }`; `RepositoryService::with_factory_directory(self, Option<PathBuf>) -> Self`; `RepositoryOperation::WriteDefinition`, `LocalStep::DefinitionIntent`, `LocalStep::DefinitionCommitted` (both checkpoints, each its own `continued`), `OperationAction::WriteDefinition` (`write_definition`, after `ContextSyncLocal` in `ALL`); `RepositoryErrorKind::PathNotFound`; failure points `AfterDefinitionIntent`, `AfterDefinitionCommit` (before the approval) and `AfterDefinitionApproval` (between the approval and `DefinitionCommitted`), each returning an error without undoing anything.

- [ ] **Step 1: Merge main** (Global Constraints), and tell the Cycle 02 session that this task edits `ACTION_WORDS`.
- [ ] **Step 2: Write the failing tests** in `src/repository/definition_write_tests.rs`:
  - `the_commit_holds_only_the_written_path`: a root with a staged change to `README.md` and an unstaged change to `src/x`; an `agent add` commits a tree differing from its parent only at `.manyhands/factory/agents/a.md` (its directories created); `README.md` is still staged and `src/x` still modified afterwards; the Git index differs from before only in the agent file's entry, which equals the committed blob.
  - `every_refusal_of_the_write_step` (table, one row per domain row of Cycle K-8's table except the identity and the pull-request rows): invalid configuration committed at HEAD; an uncommitted edit of `.manyhands/config.toml` that does not refuse; another branch checked out; the path staged; the path changed in the working tree; `occupied_path` (a present agent, a present queue with another owner, a parent that is a symbolic link in the working tree, a parent that is a file at HEAD); `path_not_found` (each of its three causes); an unparsable base; a problem the write introduces; a problem the base already had, which does not refuse; `agent save` with a stale observation; `already_applied` (approval null, no store row). Each refusal leaves HEAD, the index, the working tree and the store as they were.
  - `line_ending_conversion_is_not_a_change` (`core.autocrlf=true` set in the repository's own configuration, a workflow checked out with CRLF): `queue save` is not refused as `worktree_not_clean`, and the committed blob has LF.
  - `every_required_outcome_of_a_stopped_write` (table, design Part D's W1 to W7, W9 and W10): each row makes its state with a failure point (W2 after the intent; W4 after the commit, and again after the approval, so the transaction runs twice; W5 after `DefinitionCommitted` by stopping the hand-off) or by hand (W3: a commit made by another writer between the intent and the retry; W4 with HEAD moved on by another commit after the write's commit; W6: an edit of the file after the clean check, through a test hook the step calls between steps 3 and 9; W7: a commit made through the same hook; W10: HEAD switched to another branch before the retry), then calls the outer entry again with the same request, or runs `operation abandon`, and asserts the row's outcome: one commit at most, on the primary only, the answer a first run gives, the store's row, the operation's final state, and the index entry and file left as the row says. W8 and `operation resume`'s column are Task 7's conformance rows.
  - `a_stopped_write_holds_the_other_writes`: while a write is stopped at W2, another `agent add` answers `recovery_required` naming it.
  - `a_write_over_a_waiting_file_approves_nothing` (decision 2; table): with a factory directory and a URL, a base absent gives `recorded`; a base whose approval digest equals it gives `recorded`, the store holding the new digest; a base present with no approval gives `waiting`, the store unchanged; a base with another approved digest gives `waiting`; a `factory approve`-recorded row of another digest is not overwritten; no factory directory, or no URL, gives `not_applicable`; a directory where `store.sqlite3` should be gives `unrecorded`, the commit standing.
  - `the_index_is_current_after_a_write`: after an `agent add`, the index reads current (design Unverified, first item).
  - The step-name pin (E-19), `LOCAL_ACTIONS` (E-20), `PathNotFound`'s row in `outcome_tests.rs` (E-21), `ACTION_WORDS` and its test (E-23), the operation enumerations (E-9, E-25), and the local-action pin (E-26).
- [ ] **Step 3: Run each red** by exact name against stubs; record.
- [ ] **Step 4: Design checkpoint.** Before the domain step's code, send the tests and the planned mechanism (how a retry finds its own commit from the acceptance position and Git, and re-derives the approval answer, with no registry migration; each step's checkpoint and authoritative state; the lease; the approval transaction; the one-path checkout; the abandon class; the refusal kinds) to a reviewer on the most capable model with design Part D, F-6, F-16, F-17 and F-18; apply its findings; record them as rulings in the ledger; add the checkpoint ticket comment. A finding that changes a required outcome stops for the owner.
- [ ] **Step 5: Implement** the operation and steps (every total match the compiler names), the one-path clean check, `one_path_tree`, the one-path checkout (`publish_path_index`), the domain step with its required outcomes and its outer entry, approval by write, `with_factory_directory`, and the schemas' and desktop's operation values. `write_definition` and `with_factory_directory` are public methods of a public type, so the dead-code lint does not reach them before Task 7 and Task 10 call them.
- [ ] **Step 6: Run the tests green**, by exact name (the desktop test under `--bin manyhands --features desktop-test-support`, on its own).
- [ ] **Step 7: Commit** `factory: the definition write step`; push.

### Task 7: The Four Writes At The Boundary And On The Command Line, And `pull_request_mode`

**Files:** as the File Map's Task 7 row.

**Interfaces:**
- Consumes: Task 6.
- Produces: `Command::{AgentAdd, AgentSave, QueueAdd, QueueSave}`; `Mutation::{AgentAdd, AgentSave, QueueAdd, QueueSave}` sharing `DefinitionWriteBinding`; `ResultCode::PullRequestMode`; `RepositoryErrorKind::PullRequestMode`; the catalog's four verbs; `CliEnv` member `factory: Option<PathBuf>` (E-16).

- [ ] **Step 1: Write the failing tests.**
  - The four rows of E-11 in `tests/mutation_replay/` (replay byte for byte, a changed input `request_mismatch`, a refused request keeping no record, `--prepare` `not_confirmable`), and for one write the remaining required outcomes: W8, and `operation resume` answering `original_request_required` for a write stopped at W2, W4 and W5 (decision 14).
  - `pull_request_mode` under the lease: a mode change committed between acceptance and the lease (through the lifecycle's lease hook) answers `pull_request_mode` and commits nothing (Cycle K-8's row; `RepositoryErrorKind::PullRequestMode`).
  - E-12's and E-22's rows in `src/repository/mutation/command.rs`'s tests (setup gate `Refused`, publication gate `Carries`).
  - `PullRequestMode`'s row in `outcome_tests.rs` (E-21) and `DESIGN_CODES` (E-13).
  - `cli` target, `tests/cli/factory.rs` (new module): `factory::agent_add_commits_one_file_and_publishes_nothing` (JSON `ok`, `data.change` `added`, effects publication `not_requested`, HEAD's parent the old HEAD, the remote-tracking ref unchanged); `factory::every_write_refusal_answers_its_code` (table through the binary: `pull_request_mode` with exit 3 and no request record, from a committed configuration with `integration = "pull_request"`; `wrong_branch` with the root on another branch; `invalid_input` for a `take` with an unknown member; `occupied_path`; `path_not_found`; `already_applied`), each row the `cli` case E-14's `C5_ROWS` names; `factory::a_write_without_an_identity_answers_identity_required` (the environment with no identity at any level); `factory::publication_off_does_not_refuse_a_write` (a registration enabled `--local-only`); `factory::queue_add_keeps_the_workflow_s_comments`.
  - The goldens `agent_add.json`, `agent_save.json`, `queue_add.json`, `queue_save.json` and `agent_add_pull_request_mode.json`, each by its case; E-24's test.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement** the commands (every total match in `command.rs`, `mod.rs` and, where the compiler finds them, `src/desktop/`), the binding (`prepare` with the form check and `pull_request_mode` before acceptance, R-19; the domain step's second mode check), the stored-data arms in `dto.rs`, `PullRequestMode` in `src/results.rs` with both schemas' `code` enumerations and `outcome.rs`'s arm, the catalog's four `CommandSpec` literals (`C5`), the CLI handlers in `src/bin/manyhands-cli/factory.rs`, the input schemas and examples, `definition_write.schema.json`; the named edits E-1 (four verbs), E-3, E-4, E-5, E-6, E-7, E-8, E-9 (`code`), E-10 (82), E-13, E-14 with D-5's audit lines and `errors-and-exit-codes.md`'s new code (D-6) in this commit, E-15 (the four writes) with their `autonomy.md` cells ("show the person first") in both skill trees, E-16; and the four taxonomy rows in `docs/RFC/cli-contract.md`. 
- [ ] **Step 4: Run the tests green**, by exact name, and every named edit's test by exact name (among them `--test cli inventory::the_catalog_and_the_rfc_taxonomies_name_the_same_verbs -- --exact`, `--test mutation_contract every_result_code_has_a_mutation_golden_or_a_reason_none_has_it -- --exact`, and E-14's tests in `collaboration_exits` and `recovery_tables`), and one `cli_remote` case by exact name, since E-16 changes the environment every `cli_remote` case uses (AGENTS.md: when unsure, run it).
- [ ] **Step 5: Commit** `cli: agent and queue writes; pull_request_mode`; push. Ticket comment (Tasks 5 to 7).

### Task 8: The Agent Reads

**Files:** `src/repository/read/factory.rs`, `dto.rs`; `src/bin/manyhands-cli/factory.rs`, `catalog.rs`, `dispatch.rs`, `human.rs`; `schemas/v1/agent_list.schema.json`, `agent_show.schema.json`, `agent_check.schema.json`, `definition_problem.schema.json`, `governance.schema.json`; goldens.

**Interfaces:**
- Consumes: Tasks 1 to 3 and 7.
- Produces: `RepositoryService::agent_list(&self, repo: &ResolvedRepository) -> Result<AgentListDto, ReadError>`, `agent_show(&self, repo, name: &str) -> Result<AgentShowDto, ReadError>`, `agent_check(&self, repo) -> Result<AgentCheckDto, ReadError>`; `pub(crate) fn published_blob(repository: &git2::Repository, config: &RepositoryConfig, publication: Publication, path: &str) -> Option<bool>`.

- [ ] **Step 1: Write the failing tests.**
  - `cli` target: `factory::agent_list_marks_each_file_published` (table: equal at `refs/remotes/origin/main` gives `true`; changed after the ref was written, and absent there, give `false`; publication off, no publication remote, and a remote with no tracking ref give `null`); `factory::the_agent_reads_need_no_checkout_and_work_in_any_mode` (decision 10: with the root on another branch, with a dirty tree, and in a pull-request repository, each read answers `ok`); `factory::agent_show_gives_an_observation_agent_save_accepts`; `factory::agent_check_names_every_problem_and_answers_ok` (an invalid set gives `ok` with `valid` false; a hub in the same data directory contesting the root gives governance `conflict`); `factory::a_repository_without_definitions_lists_nothing`; `factory::a_prompt_s_control_characters_are_escaped` (a body holding `ESC [31m` prints escaped in human `agent show`).
  - The JSON goldens `agent_list.json` (with `actions` as `{status, action}` pairs), `agent_show.json`, `agent_check.json` and the text golden `agent_list_text.txt`, each by its case.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement**, with the three verbs' `CommandSpec` literals (`C5`; `agent show` with a `NAME` option), E-1, E-3 (`NO_INPUT`), E-5, E-6, E-7, E-8, E-9 (the new enumerations), E-10 (85) and the taxonomy rows.
- [ ] **Step 4: Run the tests green**, by exact name, and every named edit's test by exact name.
- [ ] **Step 5: Commit** `cli: agent list, show and check`; push.

### Task 9: The Queue Reads And The Desktop's Read

**Files:** `src/repository/read/factory.rs`, `dto.rs`; `src/bin/manyhands-cli/factory.rs`, `catalog.rs`, `dispatch.rs`, `human.rs`; `schemas/v1/queue_list.schema.json`, `queue_show.schema.json`; goldens; desktop files only if Cycle 02 has merged.

**Interfaces:**
- Consumes: Tasks 3 and 8; `list_tickets_ordered`.
- Produces: `RepositoryService::queue_list(&self) -> Result<QueueListDto, ReadError>`, `queue_show(&self, name: &str) -> Result<QueueShowDto, ReadError>`, `declared_queue_names(&self, repo: &ResolvedRepository) -> Result<Vec<String>, ReadError>`.

- [ ] **Step 1: Check Cycle 02** (`git fetch origin`; merged or not), and merge main if it moved.
- [ ] **Step 2: Write the failing tests.**
  - `cli` target: `factory::queue_show_merges_two_repositories_in_ready_order` (two registrations, tickets with priorities 2, none, 1 and 1 across them: the two priority-1 tickets by ID, then 2, then none); `factory::queue_list_gives_owners_and_marks_undeclared_queues` (a ticket queue no workflow declares gives `declared` false; a repository in conflict lists both workflows' owners); `factory::an_unreadable_repository_is_listed_and_the_rest_given` (a registration whose root was removed); `factory::queue_show_refuses_an_invalid_name` (`invalid_input`).
  - Library: `repository::read::factory::tests::declared_queue_names_come_from_the_governing_workflows` (own workflow, a hub's, both in conflict: their union, sorted, without duplicates; none: empty).
  - Goldens `queue_list.json`, `queue_show.json`.
  - If Cycle 02 has merged: its queue-suggestion test extended with a definitions' queue (E-18), and a test that the workspace's background read feeds it.
- [ ] **Step 3: Run each red** by exact name; record.
- [ ] **Step 4: Implement**, with the two verbs (`--repo` refused; `queue show` with `NAME` required), E-1, E-2, E-3, E-5, E-6, E-7, E-8, E-9, E-10 (87) and the taxonomy rows; the desktop wiring only if Cycle 02 has merged (design Part E, "The desktop's read").
- [ ] **Step 5: Run the tests green**, by exact name (desktop tests under `--bin manyhands --features desktop-test-support`, on their own).
- [ ] **Step 6: Commit** `cli: queue list and show; the declared queue names`; push. Ticket comment (Tasks 8 and 9).

### Task 10: `factory approve`

**Files:** `src/bin/manyhands-cli/factory.rs`, `startup.rs`, `catalog.rs`, `dispatch.rs`, `human.rs`; `src/bin/manyhands-cli.rs` (resolving `MANYHANDS_FACTORY_DIR`, calling `with_factory_directory`); `src/results.rs` (a read envelope carrying `already_applied`); `schemas/v1/factory_approve.schema.json`; goldens.

**Interfaces:**
- Consumes: Tasks 3, 4 and 7.
- Produces: `startup::factory_directory(var: Option<OsString>, cwd: &Path) -> Result<Option<PathBuf>, ReadError>` (`None` when absent, as `data_directory`); the `factory approve` handler.

- [ ] **Step 1: Write the failing tests.**
  - `--bin manyhands-cli`: `startup::tests::factory_directory_resolves_like_the_data_directory` (absent gives `None`, empty is `invalid_path`, relative joins the working directory).
  - `cli` target, with `MANYHANDS_FACTORY_DIR` set (E-16), and a clone registered in `<factory>/data` with a set at a hand-written `refs/remotes/origin/main`: `factory::factory_approve_lists_each_waiting_file_with_its_diff` (the listing names `workflow.toml` and the agent file, each with a diff from empty; a diff holding `ESC [31m` prints escaped in human output); `factory::factory_approve_by_digest_and_its_refusals` (approving one digest leaves the other waiting; the same digest again is `already_applied`, also after the tracking ref moved to a newer version; an unknown digest, and a malformed one, are `invalid_input`; a deleted approved `workflow.toml` is listed as `removed` with its token, approving the token keeps a removal row and a retry of it is `already_applied`, and a source whose whole factory directory was deleted is still listed; approving while another process changed the row answers `external_change`); `factory::factory_approve_without_a_factory_directory_creates_nothing` (listing `ok` with `exists` false, `--digest` `path_not_found`, and neither the directory nor `data/` exists afterwards); `factory::a_write_approves_what_it_wrote` (one root registered in both the test's data directory and `<factory>/data`, its URL its publication remote's; an `agent add` through the binary; the tracking ref then pointed at the new HEAD; the next listing does not show the agent; a hand commit changing it, then an `agent save`, answers `waiting`); `factory::the_reads_change_nothing` (the six reads leave the registry file, the repository's refs, index and working tree, and the factory directory byte for byte as they were; R-27).
  - The `skills` test of E-15 with `factory approve` as the second exception, and its `autonomy.md` cell ("hand to the person") in both skill trees.
  - Goldens `factory_approve_list.json`, `factory_approve.json`, `factory_approve_list_text.txt`.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement**, with the verb (`Kind::Read`, `--repo` refused, `DIGEST` optional), E-1, E-2, E-3, E-5, E-6, E-7, E-8, E-9, E-10 (88), E-15 and the taxonomy row.
- [ ] **Step 4: Run the tests green**, by exact name.
- [ ] **Step 5: Commit** `cli: factory approve`; push.

### Task 11: The Contracts, RFCs And Skills

**Files:** `docs/RFC/cli-contract.md`, `docs/RFC/canonical-content-and-comment-schema.md`, `docs/RFC/implementation-queues.md`, `docs/PRD/implementation-queues.md`, `skills/manyhands-overview/references/autonomy.md` and its `.agents/skills/` twin.

- [ ] **Step 1: Write** D-1 to D-4 and the rest of D-6 as design "Document Amendments" lists them (D-1 includes the contract's lines 140-141 on which verbs take `--input`), each a dated paragraph ("Amended 2026-12-05 by Wave 07 Cycle 04 …"), one line per paragraph, no hard wrap. The contract's data descriptions name each published field and say which are always present.
- [ ] **Step 2: Check** that every code, field, count, operation and verb the amendments name matches the code: `grep` each against `src/` and `schemas/`; run `--test cli inventory::the_catalog_and_the_rfc_taxonomies_name_the_same_verbs -- --exact`, the `skills::` tests by exact name, and E-14's exit-table tests by exact name.
- [ ] **Step 3: Commit** `docs: Cycle 04 amendments`; push. Ticket comment (Tasks 10 and 11).

### Task 12: Gates, Review-Ready, Closure

- [ ] **Step 1: Merge main** and check `git merge-tree --write-tree HEAD origin/main`. Record whether Cycle 02 has merged; the wiring rule is applied at Step 5, immediately before the close.
- [ ] **Step 2: Final review.** A whole-branch review on the most capable model, with the Review Focus and the deferred findings; one fix wave.
- [ ] **Step 3: Gates,** once, one cargo command at a time, after messaging the Cycle 02 session: the static gates; AGENTS.md's fast tier with `--no-fail-fast`; the SSH tier for `mutation_remote` (AGENTS.md's table: `src/repository/mutation/` changed). Record each command, its counts and its time in the ledger; a failure is fixed and only its target rerun.
- [ ] **Step 4: Review-ready.** The ledger's gate section; the Cycle document's Acceptance statuses and status line; the ticket's review-ready comment (commits, tests, rulings, edits, what was not run, and that the native Build is the evidence for K-16 after merge); push. Stop for the owner's review.
- [ ] **Step 5: After approval** (its own go-ahead): if the Cycle 02 session has said it is about to close, wait until it reports its close done. Then tell the Cycle 02 session this Cycle is about to close, fetch `origin/main` immediately before the close, and report to that session when the close is done (it holds its own pre-close check until then). If Cycle 02 has merged and Task 9 did not wire its suggestions, do the wiring first (design Part E): a small task with its changed tests (only their targets rerun), a review of that task, and the owner's re-approval. Then set the ticket's status to done with `ticket save`, and `ticket close` from the main checkout, which merges into main and publishes it. Then, each with its own go-ahead: Cycle 04's boxes in the Wave 07 document (after telling the Cycle 02 session), the three documents' status and promotion, and the native Build.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1 (K-1, K-2) | 1 |
| A2 (K-3 to K-5) | 2 |
| A3 (K-6, K-7), decisions 9, 11, 13 and 15 | 3, 4 |
| A4 (K-13), decision 1 | 4 |
| A5 (K-8, K-9), decisions 12 and 14 | 5, 6, 7 |
| A6 (K-10), decision 2 | 6, 10 |
| A7 (K-11, K-12), decisions 3 and 10 | 8, 9 |
| A8 (K-14), decision 8 | 10 |
| A9 (scope item 7) | 9, or 12 Steps 1 and 5 |
| A10 (K-15, scope item 8) | 6 to 11 |
| A11 (gates; K-16) | 12; the native Build after merge |
| Decision 4 (unknown keys) | 1, 2 |
| Decision 5 (`pull_request_mode`) | 7 |
| Decision 6 (no workflow verbs; `queue add` needs `workflow.toml`) | 5, 6 |
| R-1 to R-10, R-33 | 1, 2 |
| R-11 to R-14, R-30, R-35 | 4, 6, 10 |
| R-15, R-16, R-31, R-42, R-43, R-46 | 1, 3 |
| R-17 | 9, 12 |
| R-18, R-19 | 7 |
| R-20 to R-25, R-34, R-36, R-37, R-39 to R-41, R-47 | 5, 6 |
| R-26, R-27, R-44, R-45, R-48 | 4, 7 to 10 |
| R-49 | 3, 10 |
| R-28, R-29 | 9 |
| R-32 | 7, 8 |
| R-38 | 7 |
| E-1 to E-16, E-22, E-24 | 7 to 10, as each task lists |
| E-9, E-19, E-20, E-21, E-23, E-25, E-26 | 6 (E-9 and E-21 also 7) |
| E-17 | 0 and wherever found |
| E-18 | 9 or 12 |

Proportion: the plan gives signatures, test names and their assertions, and leaves bodies to the implementer, except the store's schema (design Part C), which the next Cycle extends.
