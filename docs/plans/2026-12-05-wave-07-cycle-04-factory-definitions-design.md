---
id: 01M945PG5NWN0HHTX3QEBZ5SES
title: 'Wave 07 Cycle 04 Design: Factory Definitions'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 04 Design: Factory Definitions

Cycle document: [Wave 07 Cycle 04](../Cycles/wave-07-cycle-04-factory-definitions.md). Plan: [implementation plan](2026-12-05-wave-07-cycle-04-factory-definitions-implementation.md). Ticket: vh-r0fxr (`01M91AM397WJBTKNPQ4TMS3ZZ5`).

Status: **approved** by the owner on 2026-12-05, at revision 4 (Cycle document decision 16), not independently reviewed. Implementation: review-ready; amended from execution at review-ready (section "Amendments From Execution"). Revision 2 applied the two reviews of revision 1 and the owner's decisions 8 to 11; revision 3 the scoped re-review and the adversarial round of revision 2 and decisions 12 and 13; revision 4 the round-3 re-review and decisions 14 and 15. A third round found blockers in the write's recovery again, so revision 4 states it as required outcomes only (Part D) and leaves its mechanism to Task 6's design checkpoint (Cycle document, Review Record).

## Intent And Approval Boundary

This design says how the Cycle document's Required Contract (K-1 to K-16) is built: the library types and functions, the write path, the reads, the store, `factory approve`, the shapes the CLI publishes and the tests that prove it. The Cycle document's contract and the owner's decisions bind it; where this design and the Cycle document differ, the Cycle document wins and the difference is a defect to fix. Rulings (R-n) are this design's engineering choices inside the contract, each with its cost if wrong.

## Conventions

- "The tip" is the commit a read or check uses: the root's local primary (`refs/heads/<primary>`) for the `agent` reads and the writes, the published primary (`refs/remotes/<publication remote>/<primary>`) for `factory approve` and, later, the dispatcher.
- "A definition file" is `.manyhands/factory/workflow.toml` or `.manyhands/factory/agents/<name>.md`.
- File and line citations are at `ced86d39` and are re-checked at Task 0.
- Every new verb is catalogued as delivered by `C5`, as `context materialize` was (R-27).

## Baseline Facts

F-1. Discovery and validation ignore definition files. `classify_canonical_path` (`src/canonical.rs:844`) accepts only `docs/**/*.md`, `.manyhands/tickets/<id>/ticket.md` and `.manyhands/comments/<item>/<id>.md`. `collect_managed_out_of_path_sources` (`src/repository/discovery.rs:1780`) opens every other `*.md` outside the canonical directories and keeps it only when its front matter holds `manyhands_managed: true`; it would then be an item at an invalid path. `workflow.toml` is never read. So a committed definition file makes nothing nonconforming, unless an agent file carries `manyhands_managed` (K-3 refuses that key).

F-2. Front matter is split by `split_front_matter` (`src/canonical.rs:1105`, private): `---` then a newline at byte zero, up to a line that is `---`, with CRLF accepted. `front_matter` (`:600`, `pub(crate)`) parses it as a YAML mapping. `serde_yaml` 0.9 rejects duplicate keys.

F-3. Cycle 01's filter (`src/repository/read/items.rs`, re-exported from `manyhands::repository`): `pub struct TicketFilter` (`:87`, derives `Default`) with `status`, `ticket_type`, `project`, `team` (`Vec<String>`), `queue` and `assignee` (`PresenceFilter`), `priority` (`Vec<u32>`), `closure`, `slug`, `readiness: Option<ReadinessFilter>` and `metadata: Vec<MetadataMatch>`; `pub enum PresenceFilter { Any, AnyOf(Vec<String>), Absent }` (`:116`); `pub enum ReadinessFilter { Ready, Blocked }` (`:64`); `pub struct MetadataMatch { pub key: String, pub value: Option<String> }` (`:148`). An empty list is no condition (Cycle 01 decision 8). `TicketFilter::matches` is `pub(super)`. `ClosureFilter::Open` matches open and closing tickets (`:208`).

F-4. Cycle 01's rules (`src/canonical/fields.rs`, public through `manyhands::canonical`): `PRIORITY_MAX` (`:9`), `is_valid_queue` (`:112`), `is_valid_priority` (`:117`), `is_valid_identity` (`:125`). `is_owned_key(MetadataKind, &str)` (`src/canonical/metadata.rs:105`) names the keys Manyhands owns.

F-5. `manyhands::forge::parse` (`src/forge.rs:28`) reads `ssh://[user@]host[:port]/path` and `[user@]host:path`, drops the user, lowercases the host, trims slashes and one `.git`, and returns `None` for any other form. It keeps a port when one is given, so `ssh://h:22/x` and `h:x` differ. It is documented for links, not identity. No function compares two remote URLs today.

F-6. `remote select` is the model for a command that commits to the primary. `set_publication_remote_recorded` (`src/repository.rs:6185`) checks the configuration, the checked-out branch (`checked_out_branch`, `:12386`, `wrong_branch`) and that `.manyhands/config.toml` is clean by `ensure_configuration_path_clean` (`:13400`). That check is not a strict three-way comparison: it requires a regular, non-executable working-tree file equal to HEAD's, and accepts an index entry equal to any first-parent ancestor's canonical configuration (`:13416-13438`, `:13470-13505`), as a table test pins (`:14880-14947`); it has three callers (`:2621`, `:6216`, `src/repository/setup/change.rs:268`). The identity comes from `resolve_identity(&local_config, &local_config, …)` (`:6325`, `:13259`) where `local_config` is `repository.config()`, libgit2's merged configuration, read level by level (local, global, XDG, system; `:13271-13296`), as ticket saves read it (`:3049-3054`). It writes the file with `replace_bytes_atomically` (`:12877`, a temporary file in the parent directory), advances the journal (`LocalStep::PublicationConfigurationWritten`), builds the tree with `configuration_tree` (`:13514`), commits, restores the old bytes if the commit fails, advances the journal (`PublicationCommitted`), updates the index entry with `publish_configuration_index` (`:11186`) and hands off the index refresh (`handoff_post_authoritative`). `configuration_tree` and `publish_configuration_index` are hard-wired to `CONFIG_PATH`. It is not confirmed (`catalog.rs:620-632`).

F-7. The mutation boundary's commands are declared by `commands!` (`src/repository/mutation/command.rs:10`). Every `const fn` over `Command` is a total match: `has_operation` (`:128`), `setup_gate` (`:345`), `publication_gate` (`:403`), `needs_confirmation` (`:806`) and the others between. Their unit tests pin each command's row: `the_published_names_are_the_ones_records_hold` (`:913`), `the_stopping_commands_and_their_stages_and_confirmation` (`:963`), `every_command_has_the_setup_gate_of_the_design` (`:1291`), `every_command_has_the_publication_gate_of_the_design` (`:1378`). The boundary itself applies the setup and publication gates before `prepare` (`src/repository/mutation/execute.rs:277`, `:285`). `Mutation` has one variant for each bound command (`src/repository/mutation/mod.rs:686-688`); `DocumentCreate`, `DocumentSave` and `DocumentMove` share `DocumentBinding`.

F-8. The CLI catalog (`src/bin/manyhands-cli/catalog.rs`): `pub enum Kind` (`:16`), `pub struct CommandSpec` (`:43`), and `const fn available` (`:293`), which tags a read `C1`. Several tests count `C1`, `C2` and `C3` verbs exactly; no test counts `C5` (`context materialize` is `C5`). Two generic checks cover `C1` reads only: `tests/cli/boundaries.rs:175` (a read changes nothing) and `src/bin/manyhands-cli/dispatch_tests.rs:55-60` (each read reaches its arm). `request cancel` (`:793`) is the one verb that writes outside the mutation boundary: `Kind::Read`, `--repo` refused; `tests/cli/skills.rs` `AUTONOMY` (`:410`) pins it beside every verb with `--prepare`. The CLI contract says "Every C5 verb requires `--repo`" (`docs/RFC/cli-contract.md:138`).

F-9. No verb refuses because a repository is in pull-request mode; the mode is read with `RepositoryConfig::integration()` (`src/canonical.rs:155`). No result code says so, and no `RepositoryErrorKind` maps to `path_not_found` or to such a refusal (`src/repository/mutation/outcome.rs:41`, a total match).

F-10. Result codes are declared by `result_codes!` (`src/results.rs:507`); `publication_off` is the latest (Wave 07 Cycle 03), whose commit `83f365cd` and docs commit `0631cd02` show every place a new code touches. `tests/cli/exits.rs:633` and `tests/cli/collaboration_exits.rs:21`, `:1023` build their code unions from `docs/research/wave-03-api-audit.md` by `include_str!`, and `tests/cli/recovery_tables.rs:539` asserts that the audit's "C5 bindings and result-set key" table has 11 verbs.

F-11. `toml = "0.8"` resolves to 0.8.23, which depends on `toml_edit` 0.22.27 (`Cargo.lock`); `toml::de::Error` gives a message and a span, no field path. `toml_edit` keeps a same-line trailing comment in a value's decor. `blake3 = "1"` is a dependency. `git2 = "=0.20.4"` offers `Patch::from_buffers`, `Patch::to_buf` and `DiffOptions::context_lines`, used nowhere yet; from an empty old buffer it prints `--- a/<path>` with an `index e69de29..` line, not `/dev/null`. There is no `sha2`, `similar` or `toml_edit` direct dependency.

F-12. The CLI reads `MANYHANDS_DATA_DIR` through `startup::data_directory` (`src/bin/manyhands-cli/startup.rs:26`), which gives `None` when the variable is absent; the library's default is `default_data_directory` (`src/repository.rs:9740`). `RepositoryService::open_at` (`:1699`) creates the directory and opens and migrates the registry `manyhands.sqlite3` (`:164`). Nothing reads `MANYHANDS_FACTORY_DIR`. The CLI tests' `cli_environment` (`tests/support/cli.rs:88`) removes `MANYHANDS_DATA_DIR` and sets a temporary one, and redirects `HOME`, `XDG_DATA_HOME`, `LOCALAPPDATA` and `GIT_CONFIG_GLOBAL` (`:104-126`); on Windows `directories` reads the known-folder API, not `LOCALAPPDATA`.

F-13. `RepositoryService::list_repositories` (`src/repository/read/admin.rs:310`) gives every registration of the data directory in use, by root, with its configuration and its `publication`. `resolve_repository` (`src/repository/read/resolve.rs:237`) resolves a path. `registration_publication` (`src/repository/publication.rs:70`) reads the setting. `RemoteRefPlan::from_configuration` (`src/repository/remote/refs.rs:37`) and its `tracking_ref` (`:23`) name `refs/remotes/<remote>/<primary>`. A library test registers a repository as `src/repository/closure/test_support.rs:123-209` does: `open_at`, `enable`, `add_remote` of `ssh://fixture@127.0.0.1:1/repository`, `set_publication_remote`, and a hand-written tracking ref, with no connection.

F-14. `list_tickets_ordered(repo, &TicketFilter, TicketOrder)` (`src/repository/read/items.rs:2770`) lists one repository's tickets; `ticket_priority_order` (`:1677`, `pub(super)`) is the ready order: tickets without a priority last, then by priority, then by ID.

F-15. Hand-kept counts and lists the new verbs move: `tests/cli/inventory.rs` asserts 48 mutating verbs (`:466`), 85 catalogued (`:484`) and 24 input-taking (`:571`), and holds the `DATA` table (`:109`) and `NO_INPUT` (`:35`); `tests/support/conformance.rs:59` `HOMES` has 50 entries; `tests/mutation_contract.rs:1615` `DATA_ROOTS` has 81, read roots included, and every schema must be reachable from one and every root carried by a golden (`:1761`, `:1805`); `src/results_tests.rs:34` `DESIGN_CODES` has 76. `tests/support/cli.rs` lists the read goldens (`CLI_CASES`, `:217`; `CLI_TEXT_CASES`, `:440`) and `tests/support/mutation_golden.rs:21` the mutation goldens; every bound command needs a golden (`tests/mutation_contract.rs` `every_bound_command_has_a_golden`). `tests/read_contract.rs:729` `contract_enumerations` pins every enumeration in `schemas/v1`. Open objects are allowed only where `OPEN_OBJECTS` lists them: five `metadata` members of input schemas (`tests/cli/input_schemas.rs:436`) and five output objects (`tests/read_contract.rs:479`).

F-16. A journalled local operation is a `RepositoryOperation` with its `LocalStep`s. Its name is published: `action_name` and `operation_from_name` (`src/repository/recovery.rs:3781`, `:3822`), `local_action` (`src/repository/read/status.rs:238`) mapping to `OperationAction` (`src/repository/read/dto.rs:935`), which appears in `schemas/v1/operation.schema.json`, `blocker.schema.json`, `operation_mutation.schema.json` and `operation_abandon_preview.schema.json`; `tests/read_contract.rs:690` pins `LOCAL_ACTIONS` (17) and the desktop's `ACTION_WORDS` (`src/desktop/model/activity/copy/states.rs:333`, 24 entries) words each action. `LocalStep::is_checkpoint` (`recovery.rs:1938`) is a total match, and a test pins the step names (`recovery.rs:4210`). `writes` (`src/repository/bridges/abandon.rs:242`) says what each operation may leave behind, by a total match.

F-17. `remote select`'s re-entry starts again: `LocalStep::continued` gives `None` for `PublicationConfigurationWritten` (`src/repository/recovery.rs:1998-2035`), and a selection killed after its write and before its commit leaves the file changed, its retry refused, a limit pinned by `a_selection_killed_between_its_write_and_its_commit_leaves_the_worktree_dirty` (`tests/mutation_replay/remotes.rs:1395-1440`). `operation resume` leaves a write that stopped before or after its file write as it is and answers `original_request_required` while the request is unfinished (`src/repository/mutation/bind/resume.rs:27-45`). `src/repository/read/status_tests.rs:80` pins `OperationAction::ALL[..17]` as the local actions.

F-18. The mutation boundary records each request's acceptance position: `Position { base_ref, base_oid }` (`src/repository/mutation/evidence.rs:19-45`), the branch it commits to and where it stood at acceptance, kept in the request record. The lifecycle's operation row records the step name only (`advance_lifecycle`, `src/repository.rs:4774-4777`; the table at `src/repository/recovery.rs:652-666`), and its target is fixed when the row begins. `operation resume` runs a local write's work only through the generic index hand-off (`src/repository/mutation/bind/resume.rs:27-45`). git2 0.20.4's `TreeUpdateBuilder::create_updated` (`build.rs:756`) builds a tree from a base with one path replaced, and libgit2 refuses a commit whose first parent is not the updated ref's tip (`ErrorCode::Modified`).

## Part A: Definitions

A new library module, `src/factory/` (`pub mod factory` in `src/lib.rs`), with no GPUI dependency (R-1).

**Reading at a tip.** `read_definition_set(repository: &git2::Repository, tip: git2::Oid) -> Result<Option<DefinitionSet>, git2::Error>` walks `.manyhands/factory/` in the tip's tree. It returns `None` when the tree has no `.manyhands/factory` entry. Each entry is read only when it is a blob of mode `100644` at most 256 KiB that is valid UTF-8 (R-2); otherwise the file is listed with one problem (`not_regular`, `too_large` or `not_utf8`) and no parsed content. Entries other than `workflow.toml` and `agents/<name>.md` (a nested directory under `agents/`, a non-`.md` file, a file beside them) are listed with `unexpected_path` (R-3). Every file read carries its path, its bytes and its digest (Part C).

**Parsing by hand** (R-33). A workflow is parsed into a `toml::Table` and an agent's front matter into a `serde_yaml::Mapping`, then checked key by key, so that every fault is a problem with its dotted location (`take[1].status`, `queue[0].owner`, `actions.review_ready`), not only the first; serde's derived `deny_unknown_fields` would stop at the first and name no location (F-11). A TOML syntax error is one `malformed_toml` problem with no location.

**The workflow:**

| Key | Rule | Problem |
| --- | --- | --- |
| (any other key, at any level) | not allowed | `unknown_key` |
| `statuses` | required; non-empty list; each non-empty text without control characters; distinct | `missing_key`, `empty_list`, `invalid_value`, `duplicate_value` |
| `approval` | required; in `statuses` | `missing_key`, `invalid_value`, `unknown_status` |
| `reserved_statuses` | optional list, possibly empty (the RFC's example has `reserved_statuses = []`); each in `statuses` | `invalid_value`, `unknown_status` |
| `reserved_fields` | optional list, possibly empty; each a front-matter key (non-empty, no control character, no `=`) | `invalid_value` |
| `serves` | optional list, possibly empty; each a URL K-7 accepts; distinct after normalisation | `invalid_value`, `invalid_url`, `duplicate_value` |
| `queue` | optional; a list of tables (`[[queue]]`) | `invalid_value` |
| `queue[i].name` | required; `is_valid_queue`; distinct | `missing_key`, `invalid_queue`, `duplicate_value` |
| `queue[i].owner` | required; `is_valid_identity` | `missing_key`, `invalid_identity` |
| `actions` | optional table; each key in `statuses`; each value `close` or `notify`; `close` at most once and not on a reserved status | `unknown_status`, `invalid_value`, `duplicate_close`, `close_on_reserved` |

`reserved_statuses` naming the approval status, and `reserved_fields` naming a field that is always reserved, are allowed and change nothing (R-6). An empty list is refused only where it would read as "any" or leave nothing to do: `statuses`, `take`, and each list condition of `take` (Cycle 01 decision 8); elsewhere an empty list means none (R-46).

**Agents.** The name is the file stem and must match `^[a-z][a-z0-9-]{0,63}$` (`invalid_agent_name`, R-4). The front matter is split by the same rule as F-2 (a copy of the splitter, R-1); no front matter is `missing_front_matter`, YAML that does not parse to a mapping is `malformed_front_matter`, a blank body is `blank_prompt`.

| Key | Rule | Problem |
| --- | --- | --- |
| (any other key) | not allowed, `manyhands_managed` included | `unknown_key` |
| `harness` | required; `^[a-z][a-z0-9-]{0,63}$` | `missing_key`, `invalid_value` |
| `model` | optional; non-empty text, no control characters | `invalid_value` |
| `may_set` | optional list, possibly empty (the agent may set no status); each in the workflow's `statuses` and not reserved | `invalid_value`, `unknown_status`, `reserved_status` |
| `take` | required; non-empty list of non-empty mappings | `missing_key`, `empty_list`, `invalid_value` |

**`take` conditions** (K-4, R-7 to R-9):

| Condition | Value | Problem | Into `TakeAlternative` |
| --- | --- | --- | --- |
| (any other condition) | not allowed | `unknown_key` | |
| `queue` | non-empty list; `is_valid_queue` each | `empty_list`, `invalid_value`, `invalid_queue` | `filter.queue = PresenceFilter::AnyOf` |
| `status` | non-empty list; each in `statuses` | `empty_list`, `invalid_value`, `unknown_status` | `filter.status` |
| `type`, `project`, `team` | non-empty list of non-empty text | `empty_list`, `invalid_value` | `filter.ticket_type`, `project`, `team` |
| `assignee` | non-empty list; `is_valid_identity` each | `empty_list`, `invalid_value`, `invalid_identity` | `filter.assignee = AnyOf` |
| `no_assignee` | `true` only; not with `assignee` | `invalid_value`, `conflicting_conditions` | `filter.assignee = Absent` |
| `priority` | non-empty list of integers 0 to `PRIORITY_MAX` | `empty_list`, `invalid_value`, `invalid_priority` | `filter.priority` |
| `readiness` | `ready` only | `invalid_value` | `filter.readiness = Some(Ready)` |
| `metadata` | non-empty mapping; each key not owned (`is_owned_key(Ticket, key)`); each value a string, integer or boolean | `empty_list`, `owned_key`, `invalid_value` | `filter.metadata`, each value `Some(text)` |
| `person_commented_since` | `true` only | `invalid_value` | `person_commented_since = true` |
| `changed_since` | an agent name of the same set | `invalid_value`, `unknown_agent` | `changed_since = Some(name)` |

A list condition given a scalar is `invalid_value` (R-7). Every alternative's filter has `readiness: Some(Ready)` whether or not it says so, and `closure: ClosureFilter::Open`, which includes closing tickets (F-3); the rules that the dispatcher never takes a ticket in no queue, closed or closing stay Cycle 06's (K-4).

**Cross-references.** An agent's checks against the workflow (`unknown_status`, `reserved_status`, `unknown_agent`) run only when the set's workflow parses; when it does not, the agent is listed as not checked, and the set is invalid anyway (Part B).

**Prompts** (K-5, R-10). `PromptTemplate::parse(&str) -> Result<PromptTemplate, Vec<DefinitionProblem>>` reads `{name}` for the seven names, `{{` and `}}` as literal braces; any other `{` or `}` is `invalid_placeholder`, with the offending text in the problem's `key`. `PromptTemplate::render(&self, values: &PromptValues) -> String` substitutes the values as they are given.

**Problems** (R-5). `pub struct DefinitionProblem { pub path: String, pub code: DefinitionProblemCode, pub key: Option<String> }`, where `path` is the definition file's path and `key` the dotted location or null. The closed enumeration, published and pinned:

| Code | Where | Invalidates its file |
| --- | --- | --- |
| `not_regular`, `too_large`, `not_utf8` | any definition file | yes |
| `unexpected_path` | another path under `.manyhands/factory/` | no |
| `malformed_toml` | the workflow | yes |
| `missing_front_matter`, `malformed_front_matter`, `blank_prompt`, `invalid_agent_name` | an agent | yes |
| `unknown_key`, `missing_key`, `empty_list`, `invalid_value`, `duplicate_value` | the workflow or an agent | yes |
| `unknown_status`, `invalid_queue`, `invalid_identity`, `invalid_priority`, `invalid_url`, `close_on_reserved`, `duplicate_close` | the workflow or an agent | yes |
| `reserved_status`, `owned_key`, `conflicting_conditions`, `unknown_agent`, `invalid_placeholder` | an agent | yes |
| `workflow_missing` | the agents' directory (`path` `.manyhands/factory/agents`), when there is no workflow | the set |
| `unmatched_url` | the workflow, at `serves[i]` | no |

Governance is not a problem: a conflict, an unreadable registration and incomplete governance are reported as governance (Part B).

## Part B: Sets, URLs And Governance

**URLs** (K-7, R-14). `pub struct RepositoryUrl(String)` with `RepositoryUrl::parse(&str) -> Option<RepositoryUrl>`, built on `forge::parse` (F-5) and adding one step: a port of 22 is dropped. The text is `host[:port]/path`. `forge::parse` is unchanged, since its callers build links.

**A registration's URL, mode and set.** For a registered root, at the tip read: the committed configuration's `publication_remote`, then that remote's fetch URL in the clone's Git configuration, parsed; no remote named, a remote the clone lacks, or a URL that does not parse gives no URL. The mode is the configuration's. A registration with a pending enable setup (no configuration yet) has no set; one with a pending change setup keeps its configuration and its set (R-42). Otherwise, a registration whose configuration at the tip is missing or invalid is `unreadable` (R-31). For `Published`, the configuration committed at the registration's local primary names the tracking ref and, through its publication remote, the URL; the configuration at the published tip gives only the mode (execution ruling 3-4). Where approvals are given, a registration with a configuration and no URL is `unreadable` (ruling 3-4).

**Sets.** `DefinitionSet` holds the parsed workflow (or its problems), the agents (each parsed or with problems), the files and the set-level problems. A set with agent files and no `workflow.toml` has `workflow_missing` and is invalid. A set is valid when its workflow is valid; each agent is valid on its own (an invalid agent does not stop the others).

**Governance** (K-6). `pub fn governance(sets: &[RegisteredSet], approved: Option<&ApprovedCoverage>) -> Governance` takes, for every registration of one data directory, a `RegisteredSet { root, url, pull_request: bool, set: Result<Option<DefinitionSet>, ResultCode> }`, and, where a store is read (`factory approve`, the dispatcher), the approved `serves` of each source's workflow (`ApprovedCoverage`, read from the approved content); the agent reads pass `None`. It gives `Governance { repositories: Vec<RepositoryGovernance>, unreadable: Vec<PathBuf>, problems: Vec<DefinitionProblem> }`:

1. **Repositories.** Registrations with one URL are one repository: each is governed as all of them together (R-16). A registration without a URL is a repository of its own.
2. **Sources.** Each readable registration with a set is a source; where approvals are read, so is each registration with a URL that has approvals in the store, with or without a set, so that deleting a hub's whole `.manyhands/factory/` cannot drop its coverage (decision 13, R-49). Registrations with one URL whose sets' files have the same paths and digests are one source, named by the first root in byte order with every root listed (decision 11); with one URL and different files they stay separate sources. Registrations without a URL never merge (R-43).
3. **Coverage.** A source covers its own repository, and every repository whose URL is in its `serves`: the `serves` of its tip's workflow when that workflow parses (also when it is otherwise invalid, R-15) and none of its registrations is in pull-request mode, together with its approved `serves` whenever `approved` is given (decisions 13 and 15). So, where approvals are read, a pulled change can add coverage but not remove it: a source whose workflow is deleted, does not parse, drops a URL or turns to pull-request mode keeps covering by its approved `serves` until the change is approved, or the hub returns to direct mode, or the operator unregisters it. Without approvals (the `agent` reads), a hub in pull-request mode covers no other repository, as the RFC says.
4. **State.** Each registration is `none` (no source covers its repository), `governed` (one source), `conflict` (two or more, all named) or `unreadable` (its set could not be read, `code` given; it covers nothing).
5. **Completeness** (decision 9). When any registration is `unreadable`, every other registration's `complete` is false and `unreadable` lists the roots; Cycle 06 pauses agents for a registration that is not complete.
6. **Unmatched.** A `serves` URL that matches no registration is an `unmatched_url` problem on that workflow.

`RepositoryGovernance { root: PathBuf, state: GovernanceState, sources: Vec<PathBuf>, code: Option<ResultCode>, complete: bool }`. `Governance` also carries `sources: Vec<GovernanceSource { name, members }>` (execution ruling 8-1), and `problems` pairs each `unmatched_url` with its hub's root; `RegisteredSet` also carries `tip_exists` and `has_configuration` (rulings 3-6, 3-7).

**Reading every registration.** `RepositoryService::definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError>` lists the registrations (`list_repositories`, F-13), opens each root with `git2`, and reads its URL, its mode and its set at the tip: `DefinitionTip::Local` reads `refs/heads/<primary>`, `DefinitionTip::Published` the tracking ref (F-13), both named by the configuration committed at that registration's local primary. A registration with no such ref has no set under `Published`. A root that is gone or a Git error gives `Err(code)` for that registration only.

## Part C: The Store And Approval

**The factory directory** (K-13, R-11). `pub fn default_factory_directory() -> Option<PathBuf>` is `directories::BaseDirs::new()?.data_local_dir().join("manyhands-factory")` (`~/.local/share/manyhands-factory` on Linux). The CLI resolves `MANYHANDS_FACTORY_DIR` with `startup::factory_directory(var, cwd)`, shaped as `data_directory` (F-12): `None` when the variable is absent, `invalid_path` when empty, relative joined to the working directory; it then uses `default_factory_directory()` for `None` and passes the result to the service with `RepositoryService::with_factory_directory(self, Option<PathBuf>) -> Self`. The library never reads the variable and never creates the directory.

**The store** (R-12, R-35). `pub struct FactoryStore` over `<dir>/store.sqlite3`, with `busy_timeout` and `journal_mode=WAL` as `open_registry` does, migrated as the registry is (check, then `TransactionBehavior::Immediate`, check again, create):

```sql
CREATE TABLE store_migrations (name TEXT PRIMARY KEY);
CREATE TABLE definition_approvals (
  source TEXT NOT NULL,
  path TEXT NOT NULL,
  digest TEXT NOT NULL,
  content BLOB NOT NULL,
  approved_at TEXT NOT NULL,
  approved_by TEXT NOT NULL CHECK (approved_by IN ('write', 'approve')),
  removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
  PRIMARY KEY (source, path)
);
INSERT INTO store_migrations (name) VALUES ('definition_approvals');
```

`FactoryStore::open_existing(dir) -> Result<Option<FactoryStore>, FactoryStoreError>` gives `None` when the directory or its `store.sqlite3` is absent, creates nothing and migrates nothing: a store without the approvals table (a file another process has just created) holds no approvals. `FactoryStore::open_or_create(dir)` creates the file when the directory exists, first with `std::fs::OpenOptions` (`create_new`, mode 0600 on Unix), so that SQLite opens a file that already has it (its `-wal` and `-shm` files copy the mode); it accepts a file that exists, never truncates it, leaves its mode as it is, migrates it, and fails when the directory does not exist. Approving several entries is one transaction. Cycle 06 adds its tables as further named migrations.

**Digests** (R-13). `pub struct DefinitionDigest([u8; 32])`, the BLAKE3 hash of the file's bytes, shown as 64 lowercase hexadecimal characters, so `b3sum` gives the same text.

**Approval** (decision 1, R-14). `FactoryStore::approved(&self, source: &RepositoryUrl, path: &str) -> Result<Option<Approval>, _>` and `FactoryStore::approve(&self, source, path, digest, content, by: ApprovedBy, at: OffsetDateTime) -> Result<(), _>`, which replaces the row: one version per file. `pub fn waiting(store: Option<&FactoryStore>, source: &RepositoryUrl, files: &[DefinitionFile]) -> Result<Vec<WaitingFile>, _>` gives each file present whose digest differs from its approval or has none, and a `workflow.toml` absent from `files` whose approval exists, as a removal (decision 13); no store means every present file waits. An absent agent file never waits. An approved removal is kept as a row with `removed` 1, the removal's token as `digest` and empty content (R-48): an absent file then waits for nothing, a file present again waits as `added`, and `approved_coverage` skips the row. A `WaitingFile` holds the source, path, digest (for a removal, its token: the BLAKE3 hash of `manyhands definition removal v1`, the source, the path and the approved digest, each separated by a zero byte), the approved digest (or none), the change (`added`, `changed`, `removed`) and the unified diff. `pub fn approved_coverage(store: &FactoryStore) -> Result<ApprovedCoverage, _>` reads each approved `workflow.toml`'s `serves` for governance (Part B).

**The diff** (R-30). `pub fn unified_diff(path: &str, old: &[u8], new: &[u8]) -> String`: `git2::Patch::from_buffers` from the approved content (or empty) at `a/<path>` to the tip's content at `b/<path>`, three lines of context, as text from `Patch::to_buf` (F-11 for the header from empty).

## Part D: The Writes

**Commands** (R-18). Four new commands in `commands!` (F-7): `AgentAdd => "agent add"`, `AgentSave => "agent save"`, `QueueAdd => "queue add"`, `QueueSave => "queue save"`. In every total table they take `remote select`'s row except `publication_gate`, which is `Carries` (`remote select`'s is `Refused`). Four `Mutation` variants, `AgentAdd(AgentAddInput)`, `AgentSave(AgentSaveInput)`, `QueueAdd(QueueAddInput)`, `QueueSave(QueueSaveInput)`, share one binding, `DefinitionWriteBinding` in `src/repository/mutation/bind/definition.rs`, as the document commands share `DocumentBinding` (F-7). The binding's `fields` feed the request digest with every input member. The binding reports `identity_required` for `RepositoryErrorKind::InvalidIdentity`, as `remote select` does (`src/repository/mutation/outcome.rs:37-40`).

**Before acceptance** (a refusal keeps no request record): the boundary's setup gate (`setup_pending`, F-7); then the binding's `prepare`: the root resolved; the input checked for form (`invalid_input`); the configuration committed at HEAD read without the lease, answering `pull_request_mode` when it is in pull-request mode (R-19). An invalid or unreadable configuration is not answered here: it passes to the domain step, which answers `invalid_configuration`.

**What a first run does** (R-34, decisions 12 and 14). `RepositoryService::write_definition_recorded`, under the repository lease and a new journalled operation, `RepositoryOperation::WriteDefinition`, published as the action `write_definition`, whose row's target is the definition path. The CLI and the tests reach it through an outer entry, `RepositoryService::write_definition(&self, request: DefinitionWriteRequest) -> Result<DefinitionWriteOutcome, RepositoryError>`, which begins the lifecycle as `set_publication_remote` does. In order:

1. **One commit, C** (R-39). HEAD is a symbolic reference to `refs/heads/<primary>` of the configuration committed in C (`wrong_branch`), where C is HEAD's commit read once under the lease; the configuration, the base and the tree below all come from C. That configuration valid (`invalid_configuration`) and not in pull-request mode (`pull_request_mode`: the mode changed since acceptance; Task 7, with its boundary test).
2. **The path's parents** (R-40). Each parent of the path in C's tree is a tree or absent, the Git index holds no file at a parent path, and each parent that exists in the working tree is a real directory, not a symbolic link or a file (`occupied_path`).
3. **The path clean** (R-20). Git's status of the one path, with its filters applied, is unmodified in the index and the working tree, or the path is absent from all three (`worktree_not_clean`). `ensure_configuration_path_clean` is unchanged.
4. **The base**: the path's bytes in C, or none. `agent save` needs a base (`path_not_found`) whose digest equals the input's `observation` (`external_change`); `agent add` of a present file answers `already_applied` when the new bytes equal it and `occupied_path` otherwise; `queue add` and `queue save` need `workflow.toml` (`path_not_found`); `queue add` of a present queue answers `already_applied` with the same owner and `occupied_path` with another; `queue save` of an absent queue is `path_not_found`. An agent base whose front matter does not parse, and a workflow base that does not parse or writes its queues other than as `[[queue]]` tables, are `invalid_input` (R-36).
5. **The new bytes**, by a pure function `apply_definition_write(base: Option<&[u8]>, write: &DefinitionWrite) -> Result<WriteResult, DefinitionWriteRefusal>`, `WriteResult { Unchanged, Bytes(Vec<u8>) }`: an agent file in canonical form (R-24); a queue edit through `toml_edit` 0.22 that changes the `owner` of one `[[queue]]` table, keeping its trailing comment, or appends a table after the last one (R-24). `Unchanged` answers `already_applied`, with `approval` null and no store row written.
6. **The new file checked** (Part A) against the set in C with the new file in place. A problem of the new file whose code and location the base file did not have is `invalid_input` (R-36); cross-reference problems are judged against C's workflow when it parses and skipped otherwise; problems elsewhere in the set do not refuse.
7. **The identity**, from `repository.config()` read level by level, as `remote select` and ticket saves read it (`identity_required`, R-21).
8. **The intent** is journalled (step `DefinitionIntent`). Nothing has been written to the repository yet.
9. **Commit from objects** (R-39). The new blob, a tree from C with that one blob (git2's `TreeUpdateBuilder`), and a commit with C as its only parent that updates `refs/heads/<primary>` only if it still points at C: libgit2 refuses otherwise (`ErrorCode::Modified`), and the step answers `external_change`. Message `Add agent <name>`, `Change agent <name>`, `Add queue <name>` or `Change queue <name>` (R-22).
10. **Approval by write, under the lease** (K-10, R-25). When the service has a factory directory and the registration a URL, one immediate store transaction: when the store already holds the new digest for this source and path, `recorded`; otherwise, when the base is absent or the stored approval's digest equals the base's, write the approval of the new digest, `recorded`; otherwise write nothing, `waiting`. A store that cannot be opened or written gives `unrecorded`; no factory directory or no URL gives `not_applicable`.
11. **Committed** is journalled (step `DefinitionCommitted`).
12. **The index entry and the working tree** (R-41). Re-check step 2's parents. When the path's index entry still holds the base, update it to the new blob; when the working-tree file also still holds the base, write the new content through Git's checkout of that one path from the write's commit, with its filters (forced, for that path only, without pathspec matching). An index entry or file that no longer holds the base is left as it is. Hand off the index refresh as F-6 does; a hand-off left pending answers `discovery_pending` (exit 4), as `remote select`'s `IndexPending` does.

**Required outcomes** (decisions 12 and 14). The write's recovery is stated as outcomes, not as a mechanism: how a retry identifies its own commit and re-derives its answer is decided at Task 6's design checkpoint, within three constraints. No registry migration (R-47): it uses only what the mutation boundary already records for the request (its acceptance position, F-18), what Git shows and what the store holds. `DefinitionIntent` and `DefinitionCommitted` are checkpoints whose `continued` is themselves; neither is authoritative before the index hand-off begins, as `CommentCheckpointIntent` is not (F-16). `operation abandon` reports the write's path under a new `Writes` class. Each row is a test, in Task 6 where the domain alone can show it and in Task 7's conformance rows where it needs the boundary's record:

| Row | State met | The same request | `operation resume` (decision 14) |
| --- | --- | --- | --- |
| W1 | Interrupted before `DefinitionIntent` | Starts again from step 1; nothing was written | `original_request_required` |
| W2 | Intent journalled, no commit made, HEAD still C | Makes the commit and finishes (steps 9 to 12) without the clean check; answers as a first run | `original_request_required` |
| W3 | Intent journalled, no commit of this write in HEAD's history, HEAD moved off C | `external_change`; the operation ends; nothing of this write is left | `original_request_required` |
| W4 | The write's commit made, `DefinitionCommitted` not journalled, whether or not HEAD has moved on since | Finds its own commit in HEAD's history above C, runs step 10 (idempotent) and steps 11 and 12, and answers as a first run | `original_request_required` |
| W5 | `DefinitionCommitted` journalled, or the index hand-off begun | Runs what remains of step 12 and the hand-off, and gives the first run's approval answer | `original_request_required`, or the generic hand-off once it is authoritative |
| W6 | The path edited or staged by a person after step 3 | Step 12 leaves an index entry or file that no longer holds the base; the commit stands, and the edit shows as a change against it | — |
| W7 | The commit refused (HEAD moved, or another Git error) | Nothing written to the index or the working tree; `external_change` when HEAD moved | — |
| W8 | A finished request sent again | Its stored answer, byte for byte | — |
| W9 | `operation abandon` of a stopped write | Ends it: before the commit nothing is left; after it the commit stands, the report names the path whose index entry or file may lag it, and an approval not yet recorded is not recorded (the file waits for `factory approve`) | — |
| W10 | HEAD detached, or another branch checked out, when the same request re-enters | `wrong_branch`; nothing committed onto another branch | — |

While a write is stopped, the other writes and `remote select` answer `recovery_required` naming it (the lifecycle's hold).

**Refusal kinds.** The domain answers its refusals through `RepositoryErrorKind` variants; `PathNotFound` (Task 6) and `PullRequestMode` (Task 7, with the code) are new, mapped in `repository_error_code` (F-9) to `path_not_found` and the new code.

**The data** (`schemas/v1/definition_write.schema.json`): `{ type: "definition_write", path, name, source, change, digest, approval }`, `source` the normalised URL the approval is keyed by (null when there is none), `change` `added` or `changed` (null for `already_applied`), `approval` as K-10 (null for `already_applied`); `commit_oid` is in the envelope's effects as other local writes give it.

**Inputs** (`schemas/input/v1/`, R-32): `agent_add.schema.json` (`name`, `harness`, `take`, `body` required; `model`, `may_set` optional), `agent_save.schema.json` (`name`, `observation` required; `harness`, `model`, `may_set`, `take`, `body` optional; `model` and `may_set` take `null`), `queue_add.schema.json` and `queue_save.schema.json` (`name`, `owner`). `take` is an array of closed objects whose properties are the conditions of Part A, none required; `metadata` within one is an array of closed `{key, value}` objects, `value` a string, integer or boolean. No schema gains an open object.

## Part E: The Reads

None of the reads checks the checkout, the working tree or the mode (decision 10).

**`agent list --repo`** (K-11). `RepositoryService::agent_list(&self, repo: &ResolvedRepository) -> Result<AgentListDto, ReadError>`: the set at the root's local primary ref, each file with `path`, `digest`, `published` and `problems`; the workflow's `statuses`, `approval`, `reserved_statuses`, `reserved_fields`, `serves` (normalised), `queues` and `actions` (as `{status, action}` pairs, R-32) when it parses (null otherwise); each agent's `name`, `harness`, `model` and `valid`; the root's `governance` in the data directory in use (Part B, `Local`, without approvals), with `complete` and `unreadable`; and `covers`: the registrations the set governs or contests. No set at the tip gives no workflow, no agents, and `governance` as computed.

**`agent show --repo --name`**: one agent's `name`, `harness`, `model`, `may_set`, `take` (each alternative's conditions as closed objects, `metadata` as `{key, value}` pairs, R-32), `body`, `digest`, `observation` (the digest's text, R-23), `published` and `problems`. An absent agent is `path_not_found`.

**`agent check --repo`**: `{ valid, problems, governance }` for the set and the root; always `ok`.

**`published`** (decision 3, K-11): `published_blob(repository, config, publication, path) -> Option<bool>`: `Some(true)` when the file's blob ID at the local tip equals its blob ID at the published primary, `Some(false)` when it differs or is absent there, `None` when the registration has publication off, no publication remote, or no tracking ref.

**Escaping** (K-11, K-14). The human renderers print an agent's body, every definition value and `factory approve`'s diffs through the escaping every other printed field uses (CLI contract, "JSON v1 and human output"; Task 0 names the function), so no control character reaches the terminal.

**`queue list`** (K-12, R-28, R-29). `RepositoryService::queue_list(&self) -> Result<QueueListDto, ReadError>`: over `list_repositories`, for each registration its governance (`Local`) and its tickets that are not closed (`list_tickets_ordered` with `ClosureFilter::Open`); each queue name appears once, with per repository `root`, `owners` (from each covering workflow that declares the queue: one when governed, several in a conflict, none when undeclared), `declared` (`owners` not empty) and `open` (the count). A registration that fails to read is listed under `unreadable` with its code.

**`queue show --name`**: `RepositoryService::queue_show(&self, name: &str) -> Result<QueueShowDto, ReadError>`: the open tickets in the queue from every registration, merged in ready order (F-14's order compared across repositories: no priority last, then priority, then ID), each with `root`, `id`, `slug`, `title`, `status`, `readiness`, `priority`, `assignee`, `worker` and `closing`; per repository its `owners`. A name that fails `is_valid_queue` is `invalid_input`.

**The desktop's read** (scope item 7, R-17). `RepositoryService::declared_queue_names(&self, repo: &ResolvedRepository) -> Result<Vec<String>, ReadError>`: the queue names of the workflows covering the root (`Local` tip), sorted and without duplicates, empty when there are none. It does no I/O beyond Git reads and the registry, so the desktop can call it off the UI thread. Cycle 02's draft plan (managed design `01M94603H1QT04Y4W3KBEKBPCZ`, Part D item 5) rebuilds the ticket details' `Suggestions` every frame in `ItemPane::take_loaded_tickets` (`src/desktop/view/item/sheet/fields.rs`), so the names must already be loaded: the wiring is a background read of `declared_queue_names` whose result the workspace keeps beside its loaded `Tickets`, and a call of `suggestions.add(Field::Queue, Some(name))` per name in that method. The rule both Cycles state (Cycle document, scope item 7): whichever runs `ticket close` second does the wiring, each checking `origin/main` immediately before its own close; a Cycle that finds the other merged does the wiring first, as a reviewed task the owner re-approves; a session told that the other is about to close holds its own pre-close check until that close is done. Task 9 does it early if Cycle 02 has already merged then.

## Part F: `factory approve`

`factory approve [--digest <d>]` (K-14, decision 8, R-26) takes no `--repo`. The CLI resolves the factory directory (Part C). When `<factory directory>/data/manyhands.sqlite3` exists, it opens a second service over `<factory directory>/data`, the factory's own data directory, whatever `MANYHANDS_DATA_DIR` says, as every read opens its data directory (R-44); otherwise there are no registrations, and it opens nothing, since `open_at` would create the directory and the registry (F-12).

Amended at review-ready (execution rulings 4-1, 4-2, 10-1 to 10-3): the data carries no `type` tag; a removal's entry carries its token as its digest; each approval passes the digest reviewed and the stored row it expects to replace; a `removed` entry is listed only when no readable registration of the URL holds the file; `unread.reason` is an enumeration.

- **Listing**: `definition_sets(Published)` over the factory's data directory and `FactoryStore::open_existing`; for each registration with a URL, with or without a set, `waiting` over its set's files (none when it has no set, so that its approved files are listed as removals or stay approved). One entry per waiting `(source, path, digest)` (R-45), with `source`, `path`, `digest`, `approved_digest`, `change` (`added`, `changed` or `removed`), `diff` and `roots` (the registrations whose sets hold it). A `workflow.toml` absent at a source's tip whose approval exists is listed as `removed` (decision 13), with `digest` its removal token (Part C), `approved_digest` the approved digest and a diff to empty (R-48). Registrations without a published primary or a URL are listed under `unread` with the reason; `factory_directory` is `{ path, exists }`. Answers `ok` and creates nothing.
- **Approving** `--digest <d>`: `d` not 64 lowercase hexadecimal characters: `invalid_input`. No factory directory: `path_not_found`. Otherwise the same listing, then, in one transaction of `FactoryStore::open_or_create`, every entry with digest `d` is approved (`ApprovedBy::Approve`, now), each only if its stored row still holds the listing's approved digest (a compare-and-set; a row changed meanwhile answers `external_change` and approves nothing); a `removed` entry's row becomes its removal record; the answer lists them. No entry with `d`, but a stored row whose digest is `d` (an approval, or a removal's token): `already_applied`, so a retry after a poll has moved the tip, or after a removal was approved, answers as the first run did (R-45). Neither: `invalid_input`.

It is catalogued as `Kind::Read`, as `request cancel` is (F-8), keeps no request record, and is not a command of the mutation boundary (R-26). Its answers are built by a read envelope that can carry `already_applied` (a constructor added beside `Envelope::read_success`, `src/results.rs`). `tests/cli/skills.rs` `AUTONOMY` gains `` `factory approve --digest` `` as a second exception beside `request cancel`, pinning its cell in the autonomy reference (E-15); the listing is worded in the reads' cell without that phrase.

## Part G: The Library Surface For Cycles 05 And 06

Public from `manyhands::factory`: `Workflow` (with `is_reserved_status`, `is_reserved_field`, `action_for(status) -> Option<Action>`, `close_status() -> Option<&str>`), `QueueDefinition`, `Action`, `AgentDefinition`, `TakeAlternative { filter: TicketFilter, person_commented_since: bool, changed_since: Option<String> }`, `PromptTemplate`, `PromptValues`, `DefinitionSet`, `AgentEntry`, `DefinitionFile`, `DefinitionProblem`, `DefinitionProblemCode`, `DefinitionDigest`, `RepositoryUrl`, `RegisteredSet`, `ApprovedCoverage`, `approved_coverage`, `Governance`, `RepositoryGovernance`, `GovernanceState`, `governance`, `read_definition_set`, `FactoryStore`, `Approval`, `ApprovedBy`, `WaitingFile`, `waiting`, `unified_diff`, `default_factory_directory`. From `RepositoryService`: `definition_sets(DefinitionTip)`, `with_factory_directory`. Cycle 06 passes `approved_coverage` to `governance`, evaluates `TakeAlternative` (it needs `TicketFilter::matches`, or a public wrapper it adds) and the two factory conditions, and pauses agents for a registration that is in conflict, unreadable, not complete, invalid or waiting; Cycle 05 reads `Workflow`.

## Part H: Registrations And Shapes

**Catalog** (R-27). Ten `CommandSpec` literals, `Availability::Available("C5")`: `agent add`, `agent save`, `queue add`, `queue save` (`Kind::Mutation { confirmed: false, input: Required }`, options `MUTATION_INPUT`); `agent list`, `agent check` (`Kind::Read`, `--repo`); `agent show` (`Kind::Read`, `--repo`, `--name` required); `queue list` (`Kind::Read`, `--repo` refused); `queue show` (`Kind::Read`, `--repo` refused, `--name` required); `factory approve` (`Kind::Read`, `--repo` refused, `--digest` optional). New `OptionSpec`s `NAME` and `DIGEST`.

**CLI module.** `src/bin/manyhands-cli/factory.rs` (a `#[path]` line in `src/bin/manyhands-cli.rs`) with the ten handlers; `dispatch.rs` arms; human renderers for the reads (the agent list as a table, `factory approve` printing each diff), escaped; the generic mutation renderer for the writes.

**Result code.** `PullRequestMode => "pull_request_mode", Some(FailureClass::Blocked), "This repository works by pull requests; the command needs a direct repository."`, appended after `publication_off` in every ordered list, as F-10's commits did; an explicit arm in `outcome.rs`'s recovery match (no recovery action). The audit's "C5 bindings and result-set key" table gains the four writes, each with its result set, which brings `wrong_branch`, `occupied_path`, `path_not_found` and `pull_request_mode` into the C5 union of `tests/cli/collaboration_exits.rs`, each named by a `cli` case (R-38, E-14).

**Operation.** `write_definition` joins `OperationAction` and the four schemas that list it (F-16), and the desktop's `ACTION_WORDS` gains its words (E-23).

**Schemas** (`schemas/v1/`): `agent_list`, `agent_show`, `agent_check`, `queue_list`, `queue_show`, `factory_approve` (one schema, with `type` `factory_approval_list` or `factory_approval`), `definition_write`, and a shared `definition_problem` and `governance`. All closed, every property required, nullable members typed with `null`; `take`'s `metadata` as `{key, value}` pairs and the workflow's `actions` as `{status, action}` pairs keep them closed (R-32). New enumerations: `DefinitionProblemCode`, `GovernanceState` (`none`, `governed`, `conflict`, `unreadable`), the approval answer (K-10), `change` (`added`, `changed`, and `removed` in `factory approve`), `action` (`close`, `notify`), each pinned in `contract_enumerations`. Each read schema is a root in `DATA_ROOTS` (F-15).

**Goldens.** `tests/fixtures/cli_v1/`: `agent_list.json`, `agent_show.json`, `agent_check.json`, `queue_list.json`, `queue_show.json`, `factory_approve_list.json`, `factory_approve.json`, and `agent_list_text.txt`, `factory_approve_list_text.txt`. `tests/fixtures/mutation_v1/`: `agent_add.json`, `agent_save.json`, `queue_add.json`, `queue_save.json` (every bound command needs a golden, F-15) and `agent_add_pull_request_mode.json` (the new code's).

## Testing

Each test is at the cheapest layer that catches its regression (AGENTS.md); no SSH case, since nothing here touches a transport.

- **Library unit tests** (`src/factory/*_tests.rs`), table-driven: workflow rules and several faults in one file (A1), agents, `take` and prompts (A2), URLs and governance over hand-built `RegisteredSet`s (A3), the store and waiting (A4, a temporary factory directory, an injected `OffsetDateTime`), `apply_definition_write` (pure, one table).
- **Library tests with registrations** (`src/repository/read/factory.rs` tests): `definition_sets` over repositories registered as F-13's pattern does, a registration's URL among them (A3).
- **The write step** (`src/repository/definition_write_tests.rs`, library): Task 6's design-checkpoint tests (A5, A6), one row per required outcome W1 to W10 that the domain alone can show (W8 and the resume column are Task 7's conformance rows, since they need the boundary's record); interruptions are made with new failure points after the intent, after the commit, and between the approval and `DefinitionCommitted`, which return an error without undoing anything, as a crash would leave the repository. The identity row runs in the `cli` target, where `cli_environment` isolates `HOME` and `GIT_CONFIG_GLOBAL` (F-12, R-21).
- **CLI, `cli` target**: a new module `tests/cli/factory.rs` (`#[path]` line in `tests/cli.rs`): the writes (A5, A6), the reads (A7), `factory approve` (A8), and a check that the six reads change nothing, standing in for the `C1`-only checks of F-8 (R-27). A published primary is made by writing `refs/remotes/origin/<primary>` in the fixture, with no fetch.
- **Shared conformance** (`tests/support/conformance.rs`, `tests/mutation_replay/conformance.rs`): a row per new command for replay, `request_mismatch`, refusal without a record and `not_confirmable` (E-11). `setup_pending` is proved at this layer and by `command.rs`'s gate tables, not through the binary.
- **Contract tests**: the named edits below.

## Named Edits To Pre-Existing Tests

Each is an addition for the new verbs, code, operation or shapes; none weakens an assertion. Line numbers are at `ced86d39`. The task that makes each is in the plan.

- E-1. `src/bin/manyhands-cli/catalog_tests.rs` `DESIGN` (`:3`): the ten verbs under `C5`.
- E-2. `catalog_tests.rs` `catalog_repository_rules_and_planned_metadata_match_the_design` (`:148`): `queue list`, `queue show` and `factory approve` refuse `--repo`.
- E-3. `tests/cli/inventory.rs`: `taking.len()` 24 to 28 (`:571`); `NO_INPUT` (`:35`) gains the six verbs without input.
- E-4. `inventory.rs`: `mutating.len()` 48 to 52 (`:466`).
- E-5. `inventory.rs`: `catalogued.len()` 85 to 95 (`:484`).
- E-6. `inventory.rs` `DATA` (`:109`): ten entries.
- E-7. `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt`: regenerated (`MANYHANDS_UPDATE_GOLDEN=1`).
- E-8. `tests/support/cli.rs` `CLI_CASES` (`:217`) and `CLI_TEXT_CASES` (`:440`), `tests/support/mutation_golden.rs` `CASES` (`:21`): the new goldens.
- E-9. `tests/read_contract.rs` `contract_enumerations` (`:729`): the new enumerations; the `code` enumeration gains `pull_request_mode`; the operation action enumeration gains `write_definition`.
- E-10. `tests/mutation_contract.rs` `DATA_ROOTS` (`:1615`): 81 to 88, by task: `definition_write` (82), `agent_list`, `agent_show`, `agent_check` (85), `queue_list`, `queue_show` (87), `factory_approve` (88).
- E-11. `tests/support/conformance.rs` `HOMES` (`:59`): 50 to 54, homed in the replay target; their rows in a new module of `tests/mutation_replay/` with its `CONFORMANCE` constant, a `mod` line in `tests/mutation_replay.rs`, and a `.chain(…)` line in `tests/mutation_replay/conformance.rs`.
- E-12. `src/repository/mutation/command.rs` tests (`:913`, `:963`, `:1291`, `:1378`): a row per new command.
- E-13. `src/results_tests.rs` `DESIGN_CODES` (`:34`): 76 to 77, and the message list.
- E-14. `tests/cli/collaboration_exits.rs`: the C5 union gains `wrong_branch`, `occupied_path`, `path_not_found` and `pull_request_mode`, so `the_c5_table_and_reasons_account_for_every_code_of_the_audit`'s counts move (49 to 53 and 52 to 56 by the re-review's count, recounted at Task 0), and `C5_ROWS` (`:1089`) gains a row for each naming its `cli` case in `tests/cli/factory.rs`; `tests/cli/recovery_tables.rs:539`: the audit's C5 bindings, 11 to 15. `tests/cli/exits.rs` is unchanged, since no C2 verb answers the new code. All in the same commit as the audit's lines (D-5).
- E-15. `tests/cli/skills.rs` `AUTONOMY` (`:410`): the four writes, and `factory approve` as a second exception beside `request cancel` (decision 8).
- E-16. `tests/support/cli.rs` `cli_environment` (`:88`): removes `MANYHANDS_FACTORY_DIR`, then sets it to an absent path under the environment's temporary directory by default (so no run reaches a real factory directory, Windows included, F-12), and to a test's own directory when it asks (a new `CliEnv` member).
- E-17. Any other test that enumerates commands, codes, operations, steps or schemas and fails at Task 0's sweep or later: logged in the ledger as E-27 onward with its reason.
- E-18. If Cycle 02 merged first: its queue-suggestion test gains the definitions' source.
- E-19. `src/repository/recovery.rs`: the step-name pin (`:4210`) gains the two new steps.
- E-20. `tests/read_contract.rs` `LOCAL_ACTIONS` (`:690`): 17 to 18, `write_definition`.
- E-21. `src/repository/mutation/outcome_tests.rs` (`:107`, `:191`): the two new `RepositoryErrorKind` variants' codes.
- E-22. `src/repository/mutation/command.rs`'s other tables that the compiler or Task 0 finds for the new commands (as E-12).
- E-23. `src/desktop/model/activity/copy/states.rs` `ACTION_WORDS` (`:333`, 24 to 25) and its wording test: `write_definition`'s words. Cycle 02's area: told to that session before it is made.
- E-24. `tests/mutation_contract.rs` `every_result_code_has_a_mutation_golden_or_a_reason_none_has_it` (`:1910`): run once `agent_add_pull_request_mode.json` lands; no exemption is added.
- E-25. Any test that pins `OperationAction`'s values in `src/repository/read/` or the four operation schemas: the new value.
- E-26. `src/repository/read/status_tests.rs:80` `a_local_action_is_one_the_recovery_store_writes`: `ALL[..17]` to `ALL[..18]`, with `WriteDefinition` placed in `OperationAction::ALL` right after `ContextSyncLocal`; the stale count in `dto.rs:936`'s comment corrected.

## Document Amendments

- D-1. **CLI contract**: taxonomy rows for the ten verbs and the new counts (95 verbs, 52 mutating, 28 input-taking); "Every C5 verb requires `--repo`" (line 138) and the recovery tables' rule for C5 verbs amended for the three that refuse it; the four writes' inputs (with `take` as closed objects, R-32), data and answers (K-8's table), and their recovery; the reads' data and the departure of decision 10; `factory approve` (decision 8); `pull_request_mode` after `publication_off` in every ordered code list; `write_definition` in the operation actions; `--repo` refused for `queue list`, `queue show` and `factory approve`; the setup gate (`Refused`) and publication gate (`Carries`) rows; `MANYHANDS_FACTORY_DIR`; the sentence that names the verbs taking `--input` (lines 140-141).
- D-2. **Canonical content schema**: `.manyhands/factory/` holds tracked definition files that are not items, not indexed and not validated as items; an agent file must not carry `manyhands_managed`.
- D-3. **Implementation Queues RFC**: a dated amendment to "Definitions" recording decisions 1 to 5 and 8 to 13, the `readiness` rule, `close` on one status and empty lists (R-46).
- D-4. **Implementation Queues PRD**: an amendment note on `MH-AGENT-001` and `MH-AGENT-003` (`serves` is per set, RFC decision 9) and on `MH-AGENT-002`'s second bullet (decision 2).
- D-5. **API audit** (`docs/research/wave-03-api-audit.md`): the four writes in the "C5 bindings and result-set key" table and the new code's rows and counts, as `0631cd02` did, landed with E-14.
- D-6. **Skills**, both trees (`skills/` and `.agents/skills/`): the autonomy reference puts the four writes under "show the person first", `factory approve --digest` under "hand to the person", and the reads under "run alone" (the listing worded without the phrase `factory approve --digest`); `references/errors-and-exit-codes.md` gains `pull_request_mode`, as `0631cd02` added `publication_off`.

## Rulings

- R-1. `src/factory/` in the library, reads as `RepositoryService` methods in `src/repository/read/factory.rs`, the write binding in `src/repository/mutation/bind/definition.rs`; the front-matter splitter copied rather than made public, since `canonical`'s returns item problems. Cost if wrong: a later refactor joins the two splitters.
- R-2. Only mode `100644`, at most 256 KiB, UTF-8. Cost: an executable definition file is refused until its mode is fixed.
- R-3. `unexpected_path` is reported and invalidates nothing. Cost: a misplaced agent file (`agents/x/y.md`) is reported, not run.
- R-4. Agent and harness names `^[a-z][a-z0-9-]{0,63}$`. Cost: a name with capitals or underscores is invalid.
- R-5. One closed problem enumeration, Part A's table; governance is reported apart. Cost: a new problem is a new value (non-breaking under the contract's rule).
- R-6. Reserving an always-reserved status or field is allowed. Cost: none beyond a redundant line.
- R-7. List conditions take lists only; a scalar is `invalid_value`. Cost: `status: open` is invalid; it must be `status: [open]`.
- R-8. `metadata` conditions are equality on a string, integer or boolean, compared as text, as Cycle 01's `--metadata key=value`; there is no "key present" form. Cost: matching on a key's presence needs a later addition.
- R-9. `readiness` takes `ready` only. Cost: none, since the dispatcher never takes a blocked ticket.
- R-10. Placeholders: the seven names, `{{` and `}}`; anything else is a problem. Cost: a prompt with literal braces must double them.
- R-11. The factory directory: `MANYHANDS_FACTORY_DIR`, else `BaseDirs::data_local_dir()/manyhands-factory`; the library takes it from the service. Cost: on macOS and Windows the default sits under the platform's local data directory, which the RFC did not name.
- R-12. The store's schema above; Cycle 06 adds named migrations. Cost: a schema change in Cycle 06 is a migration, not an edit.
- R-13. BLAKE3 of the bytes, no domain prefix. Cost: a format change later invalidates every approval.
- R-14. Approval keyed by the normalised URL text and the path. Cost: changing a repository's remote URL makes every file wait again.
- R-15. A set whose workflow parses covers by `serves` even when invalid. Cost: a broken hub pauses its repositories until fixed, by intent.
- R-16. Registrations with one URL are one repository for governance, and their own sets merge only by decision 11; registrations without a URL are their own repository. Cost: two clones of one served repository are always governed alike, which is the point.
- R-17. `declared_queue_names`, wired by whichever of Cycles 02 and 04 runs `ticket close` second, each checking `origin/main` immediately before its close after telling the other session, which holds its own pre-close check until the teller reports its close done (the rule Cycle 02's revision 4 states too); any check that finds the other merged does the wiring. Cost: one small task, its review and the owner's re-approval, if Cycle 02 closes first.
- R-18. Four commands, four `Mutation` variants, one binding; unconfirmed; setup gate `Refused` and publication gate `Carries`. Cost: none known.
- R-19. `pull_request_mode` checked before acceptance from HEAD's configuration, and again under the lease; an invalid configuration passes to the domain step. Cost: none known.
- R-20. A new one-path clean check by Git's status of that path, with its filters, so that line-ending conversion does not read as a change; a one-path tree; the index entry and working tree updated by Git's checkout of that one path. `ensure_configuration_path_clean`, `configuration_tree` and `publish_configuration_index` and their three callers are unchanged, so `remote select` and setup changes behave as before. Cost: a staged change to the definition file itself refuses the write (`worktree_not_clean`).
- R-21. The identity from the merged Git configuration, as `remote select` and ticket saves read it (F-6). The no-identity case is tested through the binary, whose environment isolates the global configuration. Cost: none known.
- R-22. Commit messages `Add agent <name>`, `Change agent <name>`, `Add queue <name>`, `Change queue <name>`. Cost: none.
- R-23. `agent show`'s `observation` is the file's digest text. Cost: a save after a change and a change back is accepted, since the content is what was read.
- R-24. Agent files written whole in the order `harness`, `model`, `may_set`, `take`, then the body; `workflow.toml` edited with `toml_edit` 0.22 (already in the lock, now a direct dependency), keeping a changed value's trailing comment and appending a table after the last `[[queue]]`. Cost: front-matter comments lost on `agent save` (Known Limits).
- R-25. Approval by write runs under the lease right after the commit, as one immediate transaction that answers `recorded` when the store already holds the new digest, writes only when the base is absent or the stored digest equals the base's, and otherwise answers `waiting`; a retry that finds the write's own commit runs the same transaction again, which gives the same answer (W4, W5). Cost: none known.
- R-26. `factory approve` outside the mutation boundary, like `request cancel`, pinned in `AUTONOMY` (decision 8). Cost: no replay record; approving twice is `already_applied`.
- R-27. Every new verb tagged `C5`, built as a `CommandSpec` literal. Cost: the tag no longer names a Cycle; the `C1`-only generic checks of F-8 skip the new reads, so `tests/cli/factory.rs` checks that they change nothing.
- R-28. The queue reads list an unreadable registration with its code and carry on. Cost: none known.
- R-29. Open means not closed; closing tickets are listed and marked. Cost: none known.
- R-30. Unified diff with three lines of context through `git2::Patch`. Cost: none known.
- R-31. A registration whose set or configuration at the tip cannot be read is `unreadable` and covers nothing it can be sure of; decision 9 marks the rest incomplete. Cost: decision 9's.
- R-32. In JSON, `take` alternatives are closed objects and `metadata` conditions `{key, value}` pairs, in the inputs and in `agent show`; the agent file keeps YAML's mapping. Cost: JSON and YAML spell `metadata` differently.
- R-33. Definitions parsed into `toml::Table` and `serde_yaml::Mapping` and checked by hand, every problem with its location. Cost: more checking code than derived structures.
- R-34. One new journalled operation, `write_definition`, with two steps, through an outer entry like `set_publication_remote`'s. Cost: a published action value and the pins of F-16.
- R-35. The store file pre-created with mode 0600 before SQLite opens it. Cost: none known.
- R-36. A write refuses an unparsable base with `invalid_input`, and refuses only problems it introduces. Cost: a broken agent file is fixed by hand before `agent save` can change it.
- R-37. Recovery is Part D's required outcomes W1 to W10 (decisions 12 and 14), not `remote select`'s re-entry (F-17); its mechanism is decided at Task 6's design checkpoint. Cost: new recovery code, test-first at Task 6.
- R-38. The audit's C5 bindings table gains the four writes, and the C5 union of `tests/cli/collaboration_exits.rs` gains the codes they bring, each named by a `cli` case; no recovery-table family gains the writes, whose rows sit apart as `context cleanup`'s do (Task 0 confirms that precedent in `tests/cli/recovery_tables.rs`). Cost: none known.
- R-39. HEAD's commit read once under the lease; the configuration, base and tree from it; the commit made from objects with that commit as its only parent and `HEAD` updated only if it still points there. Cost: a concurrent commit or pull answers `external_change`, and the write is sent again.
- R-40. A parent of the path that is not a directory in the commit, the index or the working tree (a symbolic link, a file) answers `occupied_path`. Cost: a repository that keeps `.manyhands/factory` as a link cannot be written through the CLI.
- R-41. The index entry is updated when it still holds the base, and the working-tree file when it also does, by a forced checkout of that one path from the write's commit after re-checking its parents. Cost: an edit landing between that check and the checkout of the path can be overwritten; one made earlier is kept as a change against the new commit.
- R-42. A registration with a pending enable setup has no set; one with a pending change setup keeps its set. Cost: none known.
- R-43. Sources merge only between registrations that have a URL. Where approvals are not read, a source with any registration in pull-request mode covers no other repository; where they are, it keeps its approved coverage (decision 15). Cost: decision 15's.
- R-44. `factory approve` opens the factory's registry as every read opens its data directory, migrating it. Cost: a newer CLI migrates the dispatcher's registry one way, as any newer read would.
- R-45. `factory approve`'s listing is keyed by source, path and digest; `--digest` checks its form, and a digest already approved answers `already_applied`. Cost: none known.
- R-46. Empty lists are refused only in `statuses`, `take` and `take`'s list conditions; elsewhere an empty list means none. Cost: none known.
- R-47. No registry migration: the write's recovery uses the request's acceptance position (F-18), Git and the store, not new columns in the operation journal. Cost: a retry identifies its own commit from Git, which Task 6's checkpoint must show is unambiguous.
- R-48. A removal is approved by its own token, not the approved digest, so it can never collide with another file's content; the approved removal is kept as a row, so a retry answers `already_applied`. Cost: one more column in the store.
- R-49. Where approvals are read, a registration with a URL and stored approvals is a source even with no set. Cost: a hub that is meant to stop serving must have its removal approved, or be unregistered.

## Amendments From Execution

Made at review-ready, 2026-12-06, from the execution ledger (`docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-execution.md`), whose rulings decide where this design and the code differ. Not independently reviewed as a document; each ruling was made from a task review or the design checkpoint.

- **Part A.** Each agent file's read problems are on its `AgentEntry` (ruling 1-1); a `close` refused on a reserved status does not count as the one `close` (1-2); the writer refuses an agent name, queue name or owner that fails its rule before any write (5-4).
- **Part B.** The URL comes from the local primary's configuration for both tips, and with approvals a configured registration without a URL is unreadable (3-4); a never-fetched clone of a hub merges into its fetched clone's source (3-5); a pending enable setup is no set and not unreadable (3-7); a factory directory holding no definition file is no set for governance, while `agent check` still reports its stray paths (final review); the surface gains `Governance.sources` (8-1).
- **Part C.** The store's rows carry `removed`; a removal's token is the BLAKE3 hash of `manyhands definition removal v1`, the source, the path and the approved digest's hex text, each preceded by a zero byte (4-1, R-48); every approval names the digest reviewed and the stored row it expects (`PriorState`), checked in one immediate transaction, and stored digests and sources are checked on every read (4-2); diffs are forced to text, so a NUL byte cannot make a definition read as binary (Task 10 review).
- **Part D.** The tip read under the lease must be the request's acceptance position (6-2); each definition commit carries a `Manyhands-Operation: <operation id>` trailer, which a retry uses to find its own commit by walking HEAD's history (6-3, 6-9; amends R-22); `DefinitionCommitted` is authoritative by step and `operation resume` answers `original_request_required` until the index hand-off (6-4, decision 14); a refused retry before the first step discards its row (6-8); once the commit is journalled the approval is only read, and a retry never overwrites a later `factory approve` (6-10; amends R-25); a committed link, executable or tree at the path is `occupied_path` (6-6); the `take` digest text is sorted, so it does not depend on build features (Task 7 review); a request is finished as refused only when its journal row is absent (7-3); `change` describes the file (7-1).
- **Part E.** The reads' human output escapes Unicode format characters (category Cf) as well as controls, through a helper built on `field` (12-1); `agent check` lists the stray paths of a directory holding no definition file.
- **Part F.** As amended in place (4-1, 4-2, 10-1 to 10-3).
- **Part H.** The new verbs are catalogued `C5`; the counts are 95 verbs, 52 mutating and 28 input-taking; `DATA_ROOTS` 88; `HOMES` 54; `DESIGN_CODES` 77; the audit's C5 bindings 15 and the C5 unions 53 and 56.
- **Known limits added in execution** are in the Cycle document's Known Limits.

## Known Limits

The Cycle document's Known Limits.

## Unverified

- Whether a commit touching only `.manyhands/factory/` needs the index refresh hand-off F-6 makes. Task 6 keeps it and its test shows whether the index reads current after the write.
- Whether `src/desktop/` has total matches over `Command` that the four new commands reach, beyond `ACTION_WORDS`; the compiler finds them at Task 7.
- The escaping function's name (Task 0).
- Which `Writes` class abandon reports for the new operation (Task 6's checkpoint, W9).
- That git2's checkout of one path from HEAD, with its filters, updates that index entry and file and nothing else (Task 6's `the_commit_holds_only_the_written_path`).

## Design Checkpoint Obligations

Task 6 (the write step) is test-first and stops for a design checkpoint: its tests, one per required outcome W1 to W10 and per refusal, and the mechanism that meets them (how a retry finds its own commit and re-derives its answer without a registry migration, the steps' checkpoint and authoritative states, the abandon class) are reviewed on the most capable model before Task 7 puts it behind the mutation boundary and the CLI.

## Alternatives Rejected

- **Flags instead of JSON input** for the writes: an agent's prompt is a body, and the contract gives bodies no argument channel.
- **Every approved version stays approved**: decision 1.
- **Approval by every write**: decision 2.
- **Reads at the published primary only**: decision 3.
- **Ignoring unknown keys**: decision 4.
- **`invalid_configuration` for the pull-request refusal**: decision 5.
- **Workflow verbs**: decision 6.
- **A confirmed `factory approve`**: decision 8.
- **Falling back to own sets when a hub cannot be read**: decision 9.
- **Re-entry as `remote select`'s**: decision 12 (F-17).
- **A resume path that finishes the write after its commit**: decision 14.
- **A pull-request hub serving none at once, where approvals are read**: decision 15.
- **New journal columns for the write's recovery**: a one-way registry migration (R-47).
- **Removals of coverage taking effect at once**: decision 13.
- **Making `ensure_configuration_path_clean` the general check**: it is deliberately lenient for configuration changes (F-6).
- **Open `take` objects in the input schema**: the contract allows only `metadata` members to be open (F-15).
- **Approvals in the Manyhands registry**: the RFC keeps the store out of every data directory.
- **The Git blob ID as the digest**: SHA-1, not what `b3sum` or any other Manyhands digest uses.

## Risks

- **Hand-kept counts and tables.** Cycles 01 and 03 found several only at the gate. Task 0 sweeps for every test that enumerates verbs, codes, operations, steps, schemas and goldens, and the plan names each (E-1 to E-26).
- **Cycle 02 running beside it.** The shared file is `ACTION_WORDS` (E-23); whichever merges second reruns the targets both changed.
- **The trust rules of approval.** A fault could approve content nobody reviewed. Decisions 1, 2, 8, 13 and 15 are each a test row, and the final review is asked to attack them.
- **`serde_yaml` is deprecated upstream.** It is the only YAML parser in the tree; this Cycle adds no other.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | `split_front_matter` is private and returns item problems | ruling | R-1 | F-2 |
| Planning research | `forge::parse` keeps port 22 | ruling | `RepositoryUrl` drops it | F-5 |
| Planning research | `available()` tags reads `C1`, which counted tests pin | ruling | R-27 | F-8 |
| Planning research | No mode refusal exists | decision | Cycle decision 5 | F-9 |
| Planning research | `MANYHANDS_FACTORY_DIR` unread; tests do not isolate it | ruling | R-11, E-16 | F-12 |
| Planning research | `toml` drops comments on rewrite | ruling | R-24 | F-11 |
| Review of revision 1, source | The configuration clean check is lenient and has three callers | settled | R-20 rewritten; new one-path helpers | F-6 |
| Review of revision 1, source | Identity already comes from the merged configuration | settled | R-21 corrected; the identity row moved to the `cli` target | F-6, F-12 |
| Review of revision 1, both | A new operation is a published enumeration value with pinned lists | ruling | R-34, E-9, E-19 to E-25, D-1 | F-16 |
| Review of revision 1, both | `invalid_input` for the produced file is answered after acceptance | settled | K-8's table gives each row's record | Part D |
| Review of revision 1, both | TOML and YAML errors stop at the first and name no location | ruling | R-33 | F-11 |
| Review of revision 1, both | Open `take` objects | ruling | R-32 | F-15 |
| Review of revision 1, both | `DATA_ROOTS` holds read roots; the audit drives the exit unions | settled | E-10 by task; E-14 with D-5 | F-10, F-15 |
| Review of revision 1, both | Dead code between tasks; Tasks 5 and 6 too large | settled | Plan: items land with their first caller; the write split into Tasks 5, 6 and 7 | Plan |
| Review of revision 1, contract | The reads' checks against the RFC | decision | Cycle decision 10 | RFC "Definitions" |
| Review of revision 1, contract | `factory approve` trust; an unreadable hub; two clones of a hub | decision | Cycle decisions 8, 9, 11 | Cycle Review Record |
| Review of revision 1, contract | `close` on several statuses | settled | One, from the RFC's approval check step 5 | RFC "The approval check" |
| Review of revision 1, contract | A hub in pull-request mode | settled | Covers none (K-6) | RFC "The dispatcher" |
| Review of revision 1, contract | Closing tickets in the filter | settled | `ClosureFilter::Open` includes them; Cycle 06's rule | F-3 |
| Review of revision 1, contract | Escaping the diff and the prompt | settled | Part E, "Escaping" | CLI contract, human output |
| Review of revision 1, contract | Writes over an invalid base | ruling | R-36 | Part D step 5 |
| Review of revision 1, source | `open_at` creates a registry; the store's file mode | ruling | Part F; R-35 | F-12 |
| Review of revision 2, adversarial | A stopped write cannot finish: `remote select`'s re-entry starts again and its clean check refuses the written file | decision | Cycle decision 12; Part D's required outcomes W1 to W9; R-37 | F-17 |
| Review of revision 2, adversarial | A hub's coverage removed by a pulled change, or a malformed hub workflow, hands the repository to its own set | decision | Cycle decision 13; Part B step 3; removals in Part F | Part B |
| Review of revision 2, both | Base, configuration and parent not tied to one HEAD; which configuration is read | ruling | R-39 | Part D steps 1 and 9 |
| Review of revision 2, both | Approval recorded after the lease and by read-then-replace; re-entry's answer | ruling | R-25; W4, W5 | Part D step 10 |
| Review of revision 2, adversarial | Raw-byte clean check under line-ending conversion; a symbolic-link parent | ruling | R-20, R-40 | Part D steps 2 and 3 |
| Review of revision 2, re-review | `operation resume` does not finish a stopped save | settled | W2 to W5 state what resume does | F-17 |
| Review of revision 2, re-review | The RFC's example has `reserved_statuses = []` | settled | R-46 | RFC "Definitions" example |
| Review of revision 2, re-review | `actions` as a status-keyed object is open | ruling | R-32 extended | F-15 |
| Review of revision 2, re-review | The C5 union gains four codes; `exits.rs` must not change; status test pin | settled | E-14 rewritten, E-26 | F-10 |
| Review of revision 2, both | Merging sources, pending setups, two clones of one served repository, listing keys, store opening, retries of `factory approve` | ruling | R-16, R-31, R-42 to R-45; Part C | Part B, Part F |
| Round-3 re-review of revision 3 | 1 Blocking (the operation journal cannot hold what revision 3 journalled) and 9 Important (a moved HEAD after the write's commit; the branch checked on re-entry; the one-path checkout; `operation resume`; tests that need the boundary; deleting a hub's whole factory directory; a hub turning pull-request; removal entries; the mode check under the lease), 7 Minor | decision, settled and ruling | Decisions 14 and 15; Part D restated as required outcomes W1 to W10 with the mechanism left to Task 6's checkpoint (R-37, R-47); R-25, R-41 to R-43, R-48, R-49 | F-18; the source checked |
