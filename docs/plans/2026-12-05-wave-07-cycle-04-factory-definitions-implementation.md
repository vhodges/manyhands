---
id: 01M945PH05C73TJBRCYTXQCH6Z
title: 'Wave 07 Cycle 04 Implementation Plan: Factory Definitions'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 04 Implementation Plan: Factory Definitions

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Parse and validate `.manyhands/factory/workflow.toml` and `agents/<name>.md` at a branch tip, work out which definition set governs each registered repository, give people `agent add|save|list|show|check`, `queue add|save|list|show` and `factory approve`, and keep one approved version per definition file in the factory's own store.

**Architecture:** A library module, `src/factory/`, holds the types, the parsing and validation, URL normalisation, governance, the store and the diff (design Parts A to C and G). Four commands of the mutation boundary share one binding and one domain step that commits one file to the primary, with approval by write after the commit (Part D). Reads are `RepositoryService` methods (Part E). `factory approve` is a CLI verb outside the mutation boundary that opens the factory's own data directory and store (Part F).

**Tech Stack:** Rust, `git2`, `toml` and `toml_edit` 0.22 (already in the lock), `serde_yaml`, `rusqlite`, `blake3`, the CLI catalog; no SSH case.

**Spec:** [Cycle 04 design](2026-12-05-wave-07-cycle-04-factory-definitions-design.md) (revision 1), under the [Cycle document](../Cycles/wave-07-cycle-04-factory-definitions.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, not yet independently reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM397WJBTKNPQ4TMS3ZZ5` on `manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session). Cycle 02 (vh-s86v0) may build in another session: message it before any cargo command, and wait for its reply when it says it is building. Desktop tests run under `--bin manyhands` with `--features desktop-test-support`, on their own.

**Registry and data.** Never run this branch's CLI or library against the owner's registry, data directory or factory directory. Any run outside `cargo test` uses an isolated `HOME`, `MANYHANDS_DATA_DIR`, `MANYHANDS_FACTORY_DIR` and `GIT_CONFIG_GLOBAL` under a temporary root. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <module path>::<test> -- --exact`, or `--test <target> <name> -- --exact`. A test whose golden or fixture the step rewrote counts as changed. Task 0 confirms every module path this plan names, and the ledger records any correction. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a single test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- This plan adds no SSH case. `tests/mutation_remote.rs` reads the shared `HOMES` table, so it compiles against E-11's edit; it is never run between steps, and runs in Task 11's SSH tier.
- Each new test sits at the cheapest layer that catches its regression (design Testing): library tables first, then the boundary's conformance rows and goldens, then the `cli` target.
- The fast tier and the SSH tier run once, in Task 11; after a fix wave, only the targets whose code or tests changed run again.
- No real waits: no test sleeps; clocks are injected.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger with the stub's description. A table test's rows are each shown red, by one run per stub where one stub cannot fail them all.

**Test edits.** The design's named edits E-1 to E-18, and those Task 0's sweep or a later task finds, under the owner's test-edit approval: each logged in the ledger as E-19 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner. A golden rewrite is logged with its diff's summary; a rewrite of an existing golden beyond the help goldens (E-7) and the `code` enumerations stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the registration tests: a function lands in the task that first calls it from production code or a test; an enum value's total matches get arms in the task that adds it; a schema and its pins land with its first golden; the new code lands with a golden that holds it; a new verb lands with its taxonomy row in the CLI contract, its `autonomy.md` cell in both skill trees when it has `--prepare`, its `DATA` entry, the counts and the help goldens.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Tasks 5 and 11, and whenever main moves; Cycle 02 (vh-s86v0) may land meanwhile, and its merge is resolved by keeping both sides' rows and counts (a semantic break is found by running `clippy --all-targets` first). Never rebase.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM397WJBTKNPQ4TMS3ZZ5`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 11, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-r0fxr after Tasks 0, 4, 6, 8 and 10, at Task 5's design checkpoint (before Task 6), and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs, the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM397WJBTKNPQ4TMS3ZZ5 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **Approval never covers content nobody reviewed.** A write over a waiting file must record nothing (decision 2); a revert to an older approved version must wait (decision 1); `factory approve --digest` must approve only files whose content has that digest. Task 4's `one_version_per_file_and_a_revert_waits` and Task 5's `a_write_over_a_waiting_file_approves_nothing` pin them; the final review is asked to attack them.
- **A write commits one file and nothing else.** Another path's staged or unstaged change must stay where it was, and the commit's tree must differ from its parent's in exactly the one path. Task 5's `the_commit_holds_only_the_written_path` pins it.
- **A definition that looks valid but is not.** A misspelled key, a scalar where a list belongs, `readiness: blocked`, an empty list, `close` on the approval status, a symlinked or executable file: each must be a problem, never silently accepted. Tasks 1 and 2's tables, one row each.
- **Two spellings of one URL.** `ssh://git@Host:22/org/repo.git/` and `git@host:org/repo` must govern the same registration, and a hub must contest a repository's own set. Task 3's tables.
- **A repository with no definitions is unchanged.** No `.manyhands/factory/` means no set, governance `none`, an empty agent list, nothing waiting, and every existing test passing without edits beyond the named ones.

---

## File Map And Dependency Order

| File | Change | Task |
| --- | --- | --- |
| `src/lib.rs` | `pub mod factory;` | 1 |
| `src/factory/mod.rs`, `read.rs`, `workflow.rs`, `problems.rs` (+ `_tests.rs`) | reading at a tip, the workflow, problems | 1 |
| `src/factory/agent.rs`, `take.rs`, `prompt.rs` (+ `_tests.rs`) | agents, `take`, prompts, cross-references | 2 |
| `src/factory/url.rs`, `governance.rs` (+ `_tests.rs`); `src/repository/read/factory.rs` | URLs, sets, governance, `definition_sets` | 3 |
| `src/factory/store.rs`, `digest.rs`, `diff.rs` (+ `_tests.rs`); `src/repository.rs` (`with_factory_directory`) | the store, digests, waiting, diffs | 4 |
| `Cargo.toml`, `Cargo.lock` (`toml_edit = "0.22"`); `src/factory/write.rs` (+ `_tests.rs`); `src/repository.rs` (`ensure_path_clean`, `write_definition_recorded`); `src/repository/definition_write_tests.rs`; `src/results.rs`; `schemas/v1/envelope.schema.json`, `request.schema.json`; `src/repository/mutation/outcome.rs` | the write step, `pull_request_mode` | 5 |
| `src/repository/mutation/command.rs`, `mod.rs`, `bind/definition.rs`, `dto.rs`; `src/bin/manyhands-cli.rs`, `catalog.rs`, `dispatch.rs`, `factory.rs`; `schemas/input/v1/{agent,queue}_{add,save}.schema.json`; `schemas/v1/definition_write.schema.json`; `tests/fixtures/cli_input_v1/`, `tests/fixtures/mutation_v1/`; `tests/support/conformance.rs`, `cli.rs`, `mutation_golden.rs`; `tests/cli/factory.rs` | the four writes at the boundary and on the CLI | 6 |
| `src/repository/read/factory.rs`, `dto.rs`; `src/bin/manyhands-cli/factory.rs`, `human.rs`; `schemas/v1/agent_*.schema.json`, `definition_problem.schema.json` | the agent reads | 7 |
| `src/repository/read/factory.rs`; `schemas/v1/queue_*.schema.json`; desktop files only if Cycle 02 merged | the queue reads, the desktop read | 8 |
| `src/bin/manyhands-cli/factory.rs`, `startup.rs`; `schemas/v1/factory_approve.schema.json` | `factory approve`, `MANYHANDS_FACTORY_DIR` | 9 |
| `docs/RFC/cli-contract.md`, `canonical-content-and-comment-schema.md`, `implementation-queues.md`; `docs/PRD/implementation-queues.md`; `docs/research/wave-03-api-audit.md`; `skills/`, `.agents/skills/` | the amendments (D-1 to D-6) | rows with each verb; the rest 10 |

Tasks run in order: 1, 2, 3 and 4 build the library; 5 needs 1, 2 and 4; 6 needs 5; 7 needs 3; 8 needs 7; 9 needs 3 and 4; 10 and 11 last.

---

### Task 0: Baseline, References, Ledger

- [ ] **Step 1: Merge main.** In the worktree, `git fetch origin`, `git merge origin/main`, `git merge-base --is-ancestor origin/main HEAD`; record the base and the HEAD before and after. Push.
- [ ] **Step 2: Cycle 02's state.** Read whether vh-s86v0 has merged (`git log origin/main --oneline | grep -i 's86v0\|01M91AKXWABH7V40A19JQ0ZV8E'`) and record it: it decides Task 8's desktop step.
- [ ] **Step 3: Check the citations.** Every file, line and name in design F-1 to F-15 and E-1 to E-16; record each correction in the ledger.
- [ ] **Step 4: Sweep for enumerating tests.** `grep -rn` over `src/` and `tests/` for `COMMANDS`, `catalog()`, `bound_commands`, `ResultCode::ALL`, `delivered_by`, `HOMES`, `DATA_ROOTS`, `CLI_CASES`, `contract_enumerations`, `NO_INPUT`, `AUTONOMY`, `schemas/v1`, `schemas/input/v1` and `read_dir`; list each test that would fail on a new verb, code, schema or golden and is not E-1 to E-16, as E-19 onward. Read `git show 83f365cd 0631cd02 --stat` and the hunks in `tests/cli/exits.rs` and `tests/cli/collaboration_exits.rs` to fix E-14's rows.
- [ ] **Step 5: Baseline build.** Message the Cycle 02 session, then `devenv shell -- cargo check --all-features --locked`. Record the result.
- [ ] **Step 6: Ledger.** Create `docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-execution.md` with sections "Baseline", "Task log", "Rulings made in execution", "Test edits applied", "Gate runs" and "Review and closure"; commit (`docs: Cycle 04 execution ledger`), push, and add the Task 0 ticket comment.

### Task 1: Reading At A Tip, The Workflow, Problems

**Files:** `src/lib.rs`; `src/factory/mod.rs`, `read.rs`, `workflow.rs`, `problems.rs`; tests in `src/factory/read_tests.rs` and `workflow_tests.rs`.

**Interfaces:**
- Produces: `pub fn read_definition_set(repository: &git2::Repository, tip: git2::Oid) -> Result<Option<DefinitionSet>, git2::Error>`; `pub struct DefinitionFile { pub path: String, pub bytes: Option<Vec<u8>>, pub digest: Option<DefinitionDigest> }` (bytes and digest absent for a file not read); `pub struct Workflow { pub statuses: Vec<String>, pub approval: String, pub reserved_statuses: Vec<String>, pub reserved_fields: Vec<String>, pub serves: Vec<String>, pub queues: Vec<QueueDefinition>, pub actions: BTreeMap<String, Action> }` (`serves` as written; Task 3 normalises); `pub fn parse_workflow(path: &str, text: &str) -> Result<Workflow, Vec<DefinitionProblem>>`; `Workflow::is_reserved_status`, `is_reserved_field`, `action_for`; `pub struct DefinitionSet { pub workflow: Option<Result<Workflow, Vec<DefinitionProblem>>>, pub files: Vec<DefinitionFile>, pub problems: Vec<DefinitionProblem> }` (Task 2 adds `agents`); `pub struct DefinitionProblem { pub path: String, pub code: DefinitionProblemCode, pub key: Option<String> }`; `pub enum DefinitionProblemCode` with every code of design Part A, `as_str()` giving its snake-case text, and `invalidates(self) -> bool`. `DefinitionDigest` lands here as a plain BLAKE3 wrapper (`DefinitionDigest::of(&[u8])`, `to_hex()`); Task 4 adds nothing to it.

- [ ] **Step 1: Write the failing tests.**
  - `factory::read_tests::a_tip_without_a_factory_directory_has_no_set`: a `git2` repository in a tempdir with one commit and no `.manyhands/factory` gives `Ok(None)`.
  - `factory::read_tests::only_regular_utf8_files_within_the_limit_are_read` (table): `workflow.toml` as mode `100755` gives `not_regular`; a symlink at `agents/a.md` gives `not_regular`; a 256 KiB + 1 byte file gives `too_large`; bytes `0xff 0xfe` give `not_utf8`; `.manyhands/factory/notes.txt` and `agents/x/y.md` give `unexpected_path` and `invalidates()` false; a regular `workflow.toml` is read with its digest equal to `blake3::hash` of its bytes. Build trees with `git2::TreeBuilder` and `insert(name, oid, mode)`.
  - `factory::workflow_tests::every_workflow_row_parses_or_names_its_problem` (table, one row per line of design Part A's workflow table and its problem codes, plus: an unknown top-level key, an unknown key in `[[queue]]`, `malformed_toml`, `close` on the approval status and on a `reserved_statuses` entry (`close_on_reserved`), `reserved_statuses` naming the approval status accepted, a valid example equal to the RFC's `workflow.toml` without `serves` parsed to the expected `Workflow`). Each row asserts the exact `(code, key)` pairs.
- [ ] **Step 2: Run them red.** `devenv shell -- cargo test --all-features --locked --lib factory::read_tests::only_regular_utf8_files_within_the_limit_are_read -- --exact` and likewise for the other two. Expected: compile failure, then fail against a stub that returns `Ok(None)` and an empty `Workflow`; record both.
- [ ] **Step 3: Implement** `read.rs` (tree walk under `.manyhands/factory`; `agents/` entries one level deep), `problems.rs`, and `workflow.rs` (`toml::from_str` into private serde structs with `deny_unknown_fields`, then the rule table). Map `toml::de::Error` to `malformed_toml`, or to `unknown_key` with the key when the error names an unknown field.
- [ ] **Step 4: Run the three tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: read definitions at a tip and validate the workflow`; push.

### Task 2: Agents, `take`, Prompts And Cross-References

**Files:** `src/factory/agent.rs`, `take.rs`, `prompt.rs`; `src/factory/read.rs` (the set's agents and cross-references); tests `src/factory/agent_tests.rs`, `prompt_tests.rs`.

**Interfaces:**
- Consumes: Task 1's `DefinitionSet`, `Workflow`, `DefinitionProblem`; Cycle 01's `TicketFilter`, `PresenceFilter`, `ReadinessFilter`, `MetadataMatch`, `ClosureFilter`, `is_valid_queue`, `is_valid_identity`, `PRIORITY_MAX`, `is_owned_key`.
- Produces: `pub struct AgentDefinition { pub name: String, pub harness: String, pub model: Option<String>, pub may_set: Vec<String>, pub take: Vec<TakeAlternative>, pub prompt: PromptTemplate }`; `pub struct TakeAlternative { pub filter: TicketFilter, pub person_commented_since: bool, pub changed_since: Option<String> }`; `pub fn parse_agent(path: &str, text: &str) -> Result<ParsedAgent, Vec<DefinitionProblem>>` (before cross-references); `pub struct PromptTemplate`, `PromptTemplate::parse(&str) -> Result<PromptTemplate, Vec<DefinitionProblem>>`, `PromptTemplate::render(&self, &PromptValues) -> String`, `pub struct PromptValues { pub ticket, pub slug, pub title, pub repo, pub worktree, pub agent, pub worker: String }`; `DefinitionSet` gains `pub agents: Vec<AgentEntry>`, with `pub struct AgentEntry { pub name: String, pub path: String, pub parsed: Result<AgentDefinition, Vec<DefinitionProblem>>, pub checked: bool }`, and `DefinitionSet::is_valid(&self) -> bool`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::agent_tests::every_agent_row_parses_or_names_its_problem` (table): one row per line of design Part A's agent and `take` tables and their problem codes, plus: `manyhands_managed: true` gives `unknown_key`; `status: open` (a scalar) gives `invalid_value`; `readiness: blocked` gives `invalid_value`; `assignee` with `no_assignee` gives `conflicting_conditions`; `metadata: {queue: x}` gives `owned_key`; `changed_since: nobody` gives `unknown_agent`; `may_set: [merge_approved]` with `merge_approved` the approval status gives `reserved_status`; names `Reviewer`, `a_b`, `9a` and a 65-character name give `invalid_agent_name`; no front matter, malformed YAML and a blank body give `missing_front_matter`, `malformed_front_matter` and `blank_prompt`.
  - `factory::agent_tests::an_alternative_is_a_ready_open_ticket_filter`: the RFC's first agent's first alternative becomes `TicketFilter { queue: AnyOf(["implementation"]), status: ["open", "implementing", "changes_requested"], readiness: Some(Ready), closure: <open>, ..Default::default() }` with `person_commented_since` false; its second alternative has `person_commented_since` true.
  - `factory::agent_tests::agents_are_not_checked_against_a_workflow_that_does_not_parse`: a set with a malformed `workflow.toml` and an agent naming an unknown status gives the agent `checked` false and no `unknown_status`, and `is_valid()` false; a set with agents and no workflow has `workflow_missing`.
  - `factory::prompt_tests::placeholders_render_and_refuse` (table): every placeholder renders its value; `{{` and `}}` render one brace; `{nope}`, a lone `{`, a lone `}` and `{ticket` give `invalid_placeholder` with the text in `key`.
- [ ] **Step 2: Run each red** by exact name, against stubs (an agent parser returning a fixed definition; a renderer returning the template); record.
- [ ] **Step 3: Implement** `agent.rs` (a copy of the front-matter split rule, design R-1; `serde_yaml` into private structs with `deny_unknown_fields`; `take` read from a `serde_yaml::Value` per alternative so scalars and unknown conditions are problems), `take.rs`, `prompt.rs`, and the set's cross-reference pass in `read.rs`.
- [ ] **Step 4: Run the four tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: agents, take and prompt templates`; push.

### Task 3: URLs, Sets And Governance

**Files:** `src/factory/url.rs`, `governance.rs` (+ `url_tests.rs`, `governance_tests.rs`); `src/repository/read/factory.rs` (new; `mod factory;` in `src/repository/read/mod.rs`).

**Interfaces:**
- Consumes: `manyhands::forge::parse`; Tasks 1 and 2.
- Produces: `pub struct RepositoryUrl` with `parse(&str) -> Option<RepositoryUrl>` and `as_str()`; `pub struct RegisteredSet { pub root: PathBuf, pub url: Option<RepositoryUrl>, pub set: Result<Option<DefinitionSet>, ResultCode> }`; `pub enum GovernanceState { None, Governed, Conflict, Unreadable }`; `pub struct RepositoryGovernance { pub root: PathBuf, pub state: GovernanceState, pub sources: Vec<PathBuf>, pub code: Option<ResultCode> }`; `pub fn governance(sets: &[RegisteredSet]) -> (Vec<RepositoryGovernance>, Vec<DefinitionProblem>)` (the second holds `unmatched_url`); `pub enum DefinitionTip { Local, Published }`; `RepositoryService::definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError>`; `pub(crate) fn published_blob(repository: &git2::Repository, config: &RepositoryConfig, path: &str) -> Published` with `enum Published { Same, Differs, Unknown }` for Task 7.

- [ ] **Step 1: Write the failing tests.**
  - `factory::url_tests::both_forms_normalise_alike` (table): `ssh://git@Host:22/org/repo.git/`, `ssh://Host/org/repo`, `git@host:org/repo.git` and `host:org/repo` all give `host/org/repo`; `ssh://host:2222/org/repo` gives `host:2222/org/repo`; `ssh://host/Org/Repo` keeps the path's case; `https://host/org/repo`, `file:///x`, `/srv/x` and `host:` give `None`.
  - `factory::governance_tests::every_coverage_row_governs_as_designed` (table over hand-built `RegisteredSet`s): no set gives `None`; an own set gives `Governed` by itself; a hub serving B gives B `Governed` by the hub; a hub and B's own set give B `Conflict` with both roots; two hubs give `Conflict`; an invalid hub whose workflow parses still covers (`Conflict` with B's own set); a hub whose workflow is malformed covers only itself; a `serves` URL matching nothing gives `unmatched_url`; two registrations with one URL are both covered by a hub serving it and do not contest each other's own sets; an `Err(code)` set gives `Unreadable` and covers nothing.
  - `repository::read::factory::tests::definition_sets_read_each_registration_at_its_tip`: two repositories enabled in a temporary data directory (the `enabled_repository` helper of `tests/support` has a library twin; Task 0 names the one this module can reach), one with a set committed on its primary and a different set at a hand-written `refs/remotes/origin/main`; `Local` reads the first, `Published` the second; a registration without the tracking ref has no set under `Published`.
- [ ] **Step 2: Run each red** by exact name, against stubs; record.
- [ ] **Step 3: Implement** `url.rs` (wrap `forge::parse`, drop port 22, format `host[:port]/path`), `governance.rs`, and `definition_sets` (over `list_repositories`; the URL from the configuration at the tip and the clone's remote; the set from `read_definition_set`; Git failures as `Err(code)`).
- [ ] **Step 4: Run the three tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: URLs, definition sets and governance`; push.

### Task 4: The Store, Waiting And Diffs

**Files:** `src/factory/store.rs`, `diff.rs` (+ `store_tests.rs`, `diff_tests.rs`); `src/factory/mod.rs` (`default_factory_directory`); `src/repository.rs` (`RepositoryService::with_factory_directory`, a `factory_directory: Option<PathBuf>` member).

**Interfaces:**
- Produces: `pub fn default_factory_directory() -> Option<PathBuf>`; `pub struct FactoryStore` with `open_existing(dir: &Path) -> Result<Option<FactoryStore>, FactoryStoreError>`, `open_or_create(dir: &Path) -> Result<FactoryStore, FactoryStoreError>`, `approved(&self, source: &RepositoryUrl, path: &str) -> Result<Option<Approval>, FactoryStoreError>`, `approve(&self, source: &RepositoryUrl, path: &str, digest: &DefinitionDigest, content: &[u8], by: ApprovedBy, at: OffsetDateTime) -> Result<(), FactoryStoreError>`; `pub struct Approval { pub digest: DefinitionDigest, pub content: Vec<u8>, pub at: OffsetDateTime, pub by: ApprovedBy }`; `pub enum ApprovedBy { Write, Approve }`; `pub struct WaitingFile { pub source: RepositoryUrl, pub path: String, pub digest: DefinitionDigest, pub approved: Option<DefinitionDigest>, pub diff: String }`; `pub fn waiting(store: Option<&FactoryStore>, source: &RepositoryUrl, files: &[DefinitionFile]) -> Result<Vec<WaitingFile>, FactoryStoreError>`; `pub fn unified_diff(path: &str, old: &[u8], new: &[u8]) -> String`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::store_tests::a_changed_digest_waits_until_approved`: a file approved at digest A; the tip at B waits with `approved` A and a diff; after `approve(B)` nothing waits.
  - `factory::store_tests::one_version_per_file_and_a_revert_waits` (decision 1): approve A, then B; the tip back at A waits with `approved` B.
  - `factory::store_tests::absent_files_and_missing_stores`: an approved file absent at the tip never waits; with no store every present file waits with `approved` none and a diff from empty; `open_existing` on an absent directory is `Ok(None)` and creates nothing; `open_or_create` on an absent directory fails and creates nothing.
  - `factory::store_tests::the_store_is_private_and_migrates_once` (Unix only, `#[cfg(unix)]`): the created file's mode is `0o600`; opening it twice leaves one `store_migrations` row.
  - `factory::diff_tests::a_diff_shows_the_change_with_context`: `unified_diff("agents/a.md", b"a\nb\nc\n", b"a\nB\nc\n")` holds `--- a/agents/a.md`, `+++ b/agents/a.md`, `-b` and `+B`; from empty it holds every line with `+`.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement** with `rusqlite` as the registry opens its file (design Part C); `with_factory_directory` stores the path for Task 5; `default_factory_directory` per R-11.
- [ ] **Step 4: Run the five tests green**, by exact name.
- [ ] **Step 5: Commit** `factory: the store, approvals and diffs`; push. Ticket comment (Tasks 1 to 4).

### Task 5: The Write Step And `pull_request_mode` (test-first, design checkpoint)

**Files:** `Cargo.toml`, `Cargo.lock` (`toml_edit = "0.22"`); `src/factory/write.rs` (+ `write_tests.rs`); `src/repository.rs` (`ensure_path_clean`, `ensure_configuration_path_clean` calling it, `write_definition_recorded`, a `RepositoryOperation` and the `LocalStep`s it needs); `src/repository/definition_write_tests.rs`; `src/results.rs`, `src/results_tests.rs`; `schemas/v1/envelope.schema.json`, `request.schema.json`; `src/repository/mutation/outcome.rs`; the exit tables (E-14).

**Interfaces:**
- Consumes: Tasks 1, 2 and 4; `replace_bytes_atomically`, `checked_out_branch`, `resolve_identity`, the journal of F-6.
- Produces: `pub enum DefinitionWrite { AgentAdd(AgentFields), AgentSave { name: String, observation: String, patch: AgentPatch }, QueueAdd { name: String, owner: String }, QueueSave { name: String, owner: String } }`; `pub fn apply_definition_write(base: Option<&[u8]>, write: &DefinitionWrite) -> Result<WriteResult, DefinitionWriteRefusal>` with `WriteResult { Unchanged, Bytes(Vec<u8>) }`; `pub(crate) fn write_definition_recorded(&self, request: DefinitionWriteRequest, …) -> Result<DefinitionWriteOutcome, RepositoryError>` shaped as `set_publication_remote_recorded`; `pub struct DefinitionWriteOutcome { pub path: String, pub name: String, pub change: Option<Change>, pub digest: DefinitionDigest, pub approval: ApprovalByWrite, pub commit_oid: Option<git2::Oid> }`; `ResultCode::PullRequestMode`.

- [ ] **Step 1: Write the failing tests.**
  - `factory::write_tests::every_write_produces_its_bytes_or_refusal` (table over `apply_definition_write`): `agent add` writes the canonical file (keys in R-24's order, then the body); `agent save` patches each field and clears `model` and `may_set` with null; `queue add` appends a `[[queue]]` table and keeps a `# comment` line and the other keys' order byte for byte; `queue save` changes one owner and nothing else; `queue add` of the same name and owner gives `Unchanged`, with another owner `occupied_path`; `queue save` of an absent name `path_not_found`; any write giving the same bytes `Unchanged`.
  - `repository::definition_write_tests::the_commit_holds_only_the_written_path`: a root with a staged change to `README.md` and an unstaged change to `src/x`; an `agent add` commits a tree differing from its parent only at `.manyhands/factory/agents/a.md`; `README.md` is still staged and `src/x` still modified afterwards; the Git index entry for the agent file equals the committed blob.
  - `repository::definition_write_tests::every_refusal_of_the_write_step` (table, one row per line of Cycle K-8's table that the domain answers): pull-request mode, invalid configuration, another branch checked out, the path dirty in the index, the path dirty in the working tree, `agent save` with a stale observation, no identity; each answers its code and leaves HEAD, the index and the file as they were.
  - `repository::definition_write_tests::a_failed_commit_restores_the_file` (with the failure point used for `remote select`'s `BeforePublicationConfigurationCommit`, a new `FailurePoint` for this step): the file's bytes are as before and nothing is committed.
  - `repository::definition_write_tests::a_resumed_write_finishes_once` (table: interrupted after the file is written, after the commit): resuming with the same request commits once and answers as a first run would, approval `unrecorded` after a commit (R-25).
  - `repository::definition_write_tests::a_write_over_a_waiting_file_approves_nothing` (decision 2; table): a factory directory and a URL, base absent: `recorded`; base approved: `recorded`, the store holding the new digest; base not the approved version: `waiting`, the store unchanged; no factory directory or no URL: `not_applicable`; a store that cannot be written (a directory where `store.sqlite3` should be): `unrecorded`, the commit standing.
  - `repository::definition_write_tests::the_index_is_current_after_a_write`: after an `agent add`, the index reads current (design Unverified, first item).
- [ ] **Step 2: Run each red** by exact name against stubs; record.
- [ ] **Step 3: Design checkpoint.** Before the domain step's code, send the tests and the planned shape of `write_definition_recorded` (its journal steps, its lease, its resume) to a reviewer on the most capable model with design Part D and F-6; apply its findings; record them; add the checkpoint ticket comment.
- [ ] **Step 4: Implement** `write.rs` (with `toml_edit` 0.22 for the queue writes), `ensure_path_clean`, `write_definition_recorded`, and `pull_request_mode` with every place `publication_off` reached in `83f365cd` and `0631cd02` (the code's enumeration in both schemas, `DESIGN_CODES` (E-13), `outcome.rs`'s arm, the exit tables (E-14)). The code's golden lands in Task 6 with the first verb that answers it; until then `CODES_NO_MUTATION_GOLDEN_HAS` (or the list Task 0 names) holds it with the reason "answered from Task 6", removed in Task 6.
- [ ] **Step 5: Run the tests green**, by exact name, and `src/results_tests.rs`'s changed tests and E-14's tests by exact name.
- [ ] **Step 6: Commit** `factory: the definition write step and pull_request_mode`; push.

### Task 6: The Four Writes At The Boundary And On The Command Line

**Files:** as the File Map's Task 6 row.

**Interfaces:**
- Consumes: Task 5's step and types.
- Produces: `Command::{AgentAdd, AgentSave, QueueAdd, QueueSave}`; `Mutation::DefinitionWrite(DefinitionWriteInput)`, one variant whose `kind()` is the command of its `write` (as `PollOnceRetiring` maps to `PollOnce`, the other way round); the catalog's four verbs; `CliEnv` member `factory: Option<PathBuf>` (E-16).

- [ ] **Step 1: Write the failing tests.**
  - The four rows of E-11 in `tests/mutation_replay/conformance.rs` (replay byte for byte, a changed input `request_mismatch`, a refused request keeping no record, `--prepare` `not_confirmable`).
  - E-12's rows in `src/repository/mutation/command.rs`'s tests.
  - `cli` target, `tests/cli/factory.rs` (new module): `factory::agent_add_commits_one_file_and_publishes_nothing` (JSON answer `ok`, `data.change` `added`, effects publication `not_requested`, HEAD's parent the old HEAD, `origin` untouched); `factory::every_write_refusal_answers_its_code` (table over Cycle K-8's rows not covered by Task 5, through the binary: `setup_pending`, `pull_request_mode` with exit 3, `invalid_input` for a malformed `take`, `occupied_path`, `path_not_found`, `already_applied`); `factory::queue_add_keeps_the_workflow_s_comments`.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement** the commands (every total match in `command.rs`, `mod.rs` and, where the compiler finds them, `src/desktop/`), the binding (`bind/definition.rs`, `prepare` with the setup gate and `pull_request_mode` before acceptance, R-19), the stored-data arm in `dto.rs`, the catalog's four `CommandSpec` literals (`C5`), the CLI handlers in `factory.rs`, the input schemas and examples, `definition_write.schema.json`, the five mutation goldens, E-1 (four verbs), E-3, E-4, E-5, E-6, E-7, E-8, E-10, E-15 with its `autonomy.md` cells ("show the person first") in both skill trees, E-16, and the four taxonomy rows in `docs/RFC/cli-contract.md` that `the_catalog_and_the_rfc_taxonomies_name_the_same_verbs` reads. Remove Task 5's temporary golden-exemption entry.
- [ ] **Step 4: Run the tests green**, by exact name, and every named edit's test by exact name.
- [ ] **Step 5: Commit** `cli: agent and queue writes`; push. Ticket comment (Tasks 5 and 6).

### Task 7: The Agent Reads

**Files:** `src/repository/read/factory.rs`, `src/repository/read/dto.rs`; `src/bin/manyhands-cli/factory.rs`, `catalog.rs`, `dispatch.rs`, `human.rs`; `schemas/v1/agent_list.schema.json`, `agent_show.schema.json`, `agent_check.schema.json`, `definition_problem.schema.json`; goldens.

**Interfaces:**
- Consumes: Tasks 1 to 3; `published_blob`.
- Produces: `RepositoryService::agent_list`, `agent_show(repo, name)`, `agent_check(repo)`; `AgentListDto`, `AgentShowDto`, `AgentCheckDto`.

- [ ] **Step 1: Write the failing tests.**
  - `cli` target: `factory::agent_list_marks_each_file_published` (table: the file equal at `refs/remotes/origin/main` gives `true`; changed after the ref was written gives `false`; a registration with publication off gives `null`; no publication remote gives `null`); `factory::agent_show_gives_an_observation_agent_save_accepts`; `factory::agent_check_names_every_problem_and_answers_ok` (an invalid set gives `ok` with `valid` false; a hub in the same data directory contesting the root gives `governance_conflict`); `factory::a_repository_without_definitions_lists_nothing`.
  - The JSON goldens `agent_list.json`, `agent_show.json`, `agent_check.json` and the text golden `agent_list_text.txt`, each asserted by its case.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement**, with the three verbs' `CommandSpec` literals (`C5`; `agent show` with a `NAME` option), E-1, E-3 (`NO_INPUT`), E-5, E-6, E-7, E-8, E-9 (the new enumerations) and the taxonomy rows.
- [ ] **Step 4: Run the tests green**, by exact name, and every named edit's test by exact name.
- [ ] **Step 5: Commit** `cli: agent list, show and check`; push.

### Task 8: The Queue Reads And The Desktop's Read

**Files:** `src/repository/read/factory.rs`, `dto.rs`; `src/bin/manyhands-cli/factory.rs`, `catalog.rs`, `dispatch.rs`, `human.rs`; `schemas/v1/queue_list.schema.json`, `queue_show.schema.json`; goldens; desktop files only if Task 0 Step 2 found Cycle 02 merged.

**Interfaces:**
- Consumes: Tasks 3 and 7; `list_tickets_ordered`.
- Produces: `RepositoryService::queue_list()`, `queue_show(name)`, `declared_queue_names(repo)`.

- [ ] **Step 1: Write the failing tests.**
  - `cli` target: `factory::queue_show_merges_two_repositories_in_ready_order` (two registrations, tickets with priorities 2, none, 1 and 1 across them: priority 1 by ID, then 2, then none); `factory::queue_list_marks_undeclared_queues_and_unreadable_repositories` (a ticket queue no workflow declares gives `declared` false; a registration whose root was removed is listed under `unreadable` and the other is still given); `factory::queue_show_refuses_an_invalid_name` (`invalid_input`).
  - Library: `repository::read::factory::tests::declared_queue_names_come_from_the_governing_workflows` (own workflow, a hub's, both in conflict: their union, sorted, without duplicates; none: empty).
  - Goldens `queue_list.json`, `queue_show.json`.
  - If Cycle 02 merged: its queue-suggestion test extended with a definitions' queue (E-18), plus the background read the workspace keeps (design Part E).
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement**, with the two verbs (`--repo` refused, `queue show` with `NAME` required), E-1, E-2, E-3, E-5, E-6, E-7, E-8, E-9 and the taxonomy rows; the desktop wiring only if Cycle 02 merged, through Cycle 02's `ItemPane::take_loaded_tickets` and a workspace-held background read.
- [ ] **Step 4: Run the tests green**, by exact name (desktop tests under `--bin manyhands --features desktop-test-support`, on their own).
- [ ] **Step 5: Commit** `cli: queue list and show; the declared queue names`; push. Ticket comment (Tasks 7 and 8).

### Task 9: `factory approve`

**Files:** `src/bin/manyhands-cli/factory.rs`, `startup.rs`, `catalog.rs`, `dispatch.rs`, `human.rs`; `src/bin/manyhands-cli.rs` (resolving `MANYHANDS_FACTORY_DIR` and calling `with_factory_directory`); `schemas/v1/factory_approve.schema.json`; goldens.

**Interfaces:**
- Consumes: Tasks 3 and 4.
- Produces: `startup::factory_directory(var: Option<OsString>, cwd: &Path) -> Result<Option<PathBuf>, ReadError>` (as `data_directory`); the `factory approve` handler.

- [ ] **Step 1: Write the failing tests.**
  - `--bin manyhands-cli`: `startup::tests::factory_directory_resolves_like_the_data_directory` (empty is `invalid_path`, relative joins the working directory, absent gives the default).
  - `cli` target, with `MANYHANDS_FACTORY_DIR` set (E-16): `factory::factory_approve_lists_each_waiting_file_with_its_diff` (a clone registered in `<factory>/data` with a set at a hand-written `refs/remotes/origin/main`; the listing names `workflow.toml` and the agent file, each with a diff from empty); `factory::factory_approve_by_digest_and_its_refusals` (approving one digest leaves the other waiting; the same digest again is `already_applied`; an unknown digest is `invalid_input`; no factory directory: listing `ok` with `exists` false, `--digest` `path_not_found`); `factory::a_write_approves_what_it_wrote` (an `agent add` through the binary with the factory directory set and the clone's URL matching the factory clone's: the next listing does not show it; after a hand commit that changes it, an `agent save` answers `waiting`).
  - Goldens `factory_approve_list.json`, `factory_approve.json`, `factory_approve_list_text.txt`.
- [ ] **Step 2: Run each red** by exact name; record.
- [ ] **Step 3: Implement**, with the verb (`Kind::Read`, `--repo` refused, `DIGEST` optional), E-1, E-2, E-3, E-5, E-6, E-7, E-8, E-9 and the taxonomy row.
- [ ] **Step 4: Run the tests green**, by exact name.
- [ ] **Step 5: Commit** `cli: factory approve`; push.

### Task 10: The Contracts, RFCs, Audit And Skills

**Files:** `docs/RFC/cli-contract.md`, `docs/RFC/canonical-content-and-comment-schema.md`, `docs/RFC/implementation-queues.md`, `docs/PRD/implementation-queues.md`, `docs/research/wave-03-api-audit.md`, `skills/manyhands-overview/references/autonomy.md` and its `.agents/skills/` twin.

- [ ] **Step 1: Write** D-1 to D-6 as design "Document Amendments" lists them, each a dated paragraph ("Amended 2026-12-05 by Wave 07 Cycle 04 …"), one line per paragraph, no hard wrap. The contract's data descriptions name each published field and say which are always present.
- [ ] **Step 2: Check** that every code, field, count and verb the amendments name matches the code: `grep` each against `src/` and `schemas/`; run `--test cli the_catalog_and_the_rfc_taxonomies_name_the_same_verbs -- --exact`, the skills tests by exact name, and the audit's exit-table tests by exact name.
- [ ] **Step 3: Commit** `docs: Cycle 04 amendments`; push. Ticket comment (Tasks 9 and 10).

### Task 11: Gates, Review-Ready, Closure

- [ ] **Step 1: Merge main** and check `git merge-tree --write-tree HEAD origin/main`. If Cycle 02 merged since Task 8, add the desktop wiring now (Task 8's step), reviewed as a task.
- [ ] **Step 2: Final review.** A whole-branch review on the most capable model, with the Review Focus and the deferred findings; one fix wave.
- [ ] **Step 3: Gates,** once, one cargo command at a time, after messaging the Cycle 02 session: the static gates; AGENTS.md's fast tier with `--no-fail-fast`; the SSH tier for `mutation_remote` (AGENTS.md's table: `src/repository/mutation/` changed). Record each command, its counts and its time in the ledger; a failure is fixed and only its target rerun.
- [ ] **Step 4: Review-ready.** The ledger's gate section; the Cycle document's Acceptance statuses and status line; the ticket's review-ready comment (commits, tests, rulings, edits, what was not run); push. Stop for the owner's review.
- [ ] **Step 5: After approval** (its own go-ahead): set the ticket's status to done with `ticket save`, then `ticket close` from the main checkout, which merges into main and publishes it. Then, each with its own go-ahead: Cycle 04's boxes in the Wave 07 document (after telling the Cycle 02 session), and the three documents' status and promotion.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1 (K-1, K-2) | 1 |
| A2 (K-3 to K-5) | 2 |
| A3 (K-6, K-7) | 3 |
| A4 (K-13), decision 1 | 4 |
| A5 (K-8, K-9) | 5, 6 |
| A6 (K-10), decision 2 | 5, 9 |
| A7 (K-11, K-12), decision 3 | 7, 8 |
| A8 (K-14) | 9 |
| A9 (scope item 7) | 8, or 11 Step 1 |
| A10 (K-15, K-16, scope item 8) | 5 to 10 |
| A11 | 11 |
| Decision 4 (unknown keys) | 1, 2 |
| Decision 5 (`pull_request_mode`) | 5, 6 |
| Decision 6 (no workflow verbs; `queue add` needs `workflow.toml`) | 5, 6 |
| R-1 to R-10 | 1, 2 |
| R-11 to R-14, R-30 | 3, 4, 9 |
| R-15, R-16, R-31 | 3 |
| R-17 | 8 |
| R-18 to R-25 | 5, 6 |
| R-26, R-27 | 6 to 9 |
| R-28, R-29 | 8 |
| E-1 to E-16 | 5 to 9, as each task lists |
| E-17 | 0 and wherever found |
| E-18 | 8 or 11 |

Proportion: the plan gives signatures, test names and their assertions, and leaves bodies to the implementer, except the store's schema (design Part C), which the next Cycle extends.
