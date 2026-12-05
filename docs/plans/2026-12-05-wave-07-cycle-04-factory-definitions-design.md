---
id: 01M945PG5NWN0HHTX3QEBZ5SES
title: 'Wave 07 Cycle 04 Design: Factory Definitions'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 04 Design: Factory Definitions

Cycle document: [Wave 07 Cycle 04](../Cycles/wave-07-cycle-04-factory-definitions.md). Plan: [implementation plan](2026-12-05-wave-07-cycle-04-factory-definitions-implementation.md). Ticket: vh-r0fxr (`01M91AM397WJBTKNPQ4TMS3ZZ5`).

Status: **draft**, revision 1, not yet independently reviewed.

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

F-3. Cycle 01's filter (`src/repository/read/items.rs`, re-exported from `manyhands::repository`): `pub struct TicketFilter` (`:87`, derives `Default`) with `status`, `ticket_type`, `project`, `team` (`Vec<String>`), `queue` and `assignee` (`PresenceFilter`), `priority` (`Vec<u32>`), `closure`, `slug`, `readiness: Option<ReadinessFilter>` and `metadata: Vec<MetadataMatch>`; `pub enum PresenceFilter { Any, AnyOf(Vec<String>), Absent }` (`:116`); `pub enum ReadinessFilter { Ready, Blocked }` (`:64`); `pub struct MetadataMatch { pub key: String, pub value: Option<String> }` (`:148`). An empty list is no condition (Cycle 01 decision 8). `TicketFilter::matches` is `pub(super)`.

F-4. Cycle 01's rules (`src/canonical/fields.rs`, public through `manyhands::canonical`): `PRIORITY_MAX` (`:9`), `is_valid_queue` (`:112`), `is_valid_priority` (`:117`), `is_valid_identity` (`:125`). `is_owned_key(MetadataKind, &str)` (`src/canonical/metadata.rs:105`) names the keys Manyhands owns.

F-5. `manyhands::forge::parse` (`src/forge.rs:28`) reads `ssh://[user@]host[:port]/path` and `[user@]host:path`, drops the user, lowercases the host, trims slashes and one `.git`, and returns `None` for any other form. It keeps a port when one is given, so `ssh://h:22/x` and `h:x` differ. It is documented for links, not identity. No function compares two remote URLs today.

F-6. `remote select` is the model for a command that commits to the primary. `set_publication_remote_recorded` (`src/repository.rs:6185`) checks the configuration, the checked-out branch (`checked_out_branch`, `:12386`, `wrong_branch`) and that `.manyhands/config.toml` matches HEAD and the Git index (`ensure_configuration_path_clean`, `:13400`, hard-wired to that path); resolves the identity from the repository's own Git configuration only (`resolve_identity(&local_config, &local_config, …)`, `:13259`); writes the file with `replace_bytes_atomically` (`:12877`), advances the journal (`LocalStep::PublicationConfigurationWritten`), builds the tree from HEAD with the one blob replaced (`configuration_tree`, `:13514`), commits, restores the old bytes if the commit fails, advances the journal (`PublicationCommitted`), updates the Git index entry (`publish_configuration_index`, `:11186`) and hands off the index refresh (`handoff_post_authoritative`). It is not confirmed (`catalog.rs:620-632`: `confirmed: false`, input required).

F-7. The mutation boundary's commands are declared by `commands!` (`src/repository/mutation/command.rs:10`). Every `const fn` over `Command` is a total match: `has_operation` (`:128`), `setup_gate` (`:345`), `publication_gate` (`:403`), `needs_confirmation` (`:806`) and the others between. Their unit tests pin each command's row: `the_published_names_are_the_ones_records_hold` (`:913`), `the_stopping_commands_and_their_stages_and_confirmation` (`:963`), `every_command_has_the_setup_gate_of_the_design` (`:1291`), `every_command_has_the_publication_gate_of_the_design` (`:1378`).

F-8. The CLI catalog (`src/bin/manyhands-cli/catalog.rs`): `pub enum Kind` (`:16`), `pub struct CommandSpec` (`:43`), and `const fn available` (`:293`), which tags a read `C1`. Several tests count `C1`, `C2` and `C3` verbs exactly; no test counts `C5` (`context materialize` is `C5`). `request cancel` (`:793`) is the one verb that writes outside the mutation boundary: `Kind::Read`, `--repo` refused.

F-9. No verb refuses because a repository is in pull-request mode; the mode is read with `RepositoryConfig::integration()` (`src/canonical.rs:155`). No result code says so.

F-10. Result codes are declared by `result_codes!` (`src/results.rs:507`); `publication_off` is the latest (Wave 07 Cycle 03), whose commit `83f365cd` and docs commit `0631cd02` show every place a new code touches.

F-11. `toml = "0.8"` resolves to 0.8.23, which depends on `toml_edit` 0.22.27 (`Cargo.lock`). `blake3 = "1"` is a dependency. `git2 = "=0.20.4"` offers `Patch::from_buffers` and `Patch::to_buf`, used nowhere yet. There is no `sha2`, `similar` or `toml_edit` direct dependency.

F-12. The CLI reads `MANYHANDS_DATA_DIR` through `startup::data_directory` (`src/bin/manyhands-cli/startup.rs:26`); the library's default is `default_data_directory` (`src/repository.rs:9740`, `directories::ProjectDirs::from("com", "manyhands", "Manyhands")`). The registry file is `manyhands.sqlite3` (`:164`). Nothing reads `MANYHANDS_FACTORY_DIR`. The CLI tests' `cli_environment` (`tests/support/cli.rs:88`) removes `MANYHANDS_DATA_DIR` and sets a temporary one; it does not touch `MANYHANDS_FACTORY_DIR`.

F-13. `RepositoryService::list_repositories` (`src/repository/read/admin.rs:310`) gives every registration of the data directory in use, by root, with its configuration and its `publication`. `resolve_repository` (`src/repository/read/resolve.rs:237`) resolves a path. `registration_publication` (`src/repository/publication.rs:70`) reads the setting. `RemoteRefPlan::from_configuration` (`src/repository/remote/refs.rs:37`) and its `tracking_ref` (`:23`) name `refs/remotes/<remote>/<primary>`.

F-14. `list_tickets_ordered(repo, &TicketFilter, TicketOrder)` (`src/repository/read/items.rs:2770`) lists one repository's tickets; `ticket_priority_order` (`:1677`, `pub(super)`) is the ready order: tickets without a priority last, then by priority, then by ID.

F-15. Hand-kept counts the new verbs move: `tests/cli/inventory.rs` asserts 48 mutating verbs (`:466`), 85 catalogued (`:484`) and 24 input-taking (`:571`), and holds the `DATA` table (`:109`); `tests/support/conformance.rs:59` `HOMES` has 50 entries; `tests/mutation_contract.rs:1615` `DATA_ROOTS` has 81; `src/results_tests.rs:34` `DESIGN_CODES` has 76. `tests/support/cli.rs` lists the read goldens (`CLI_CASES`, `:217`; `CLI_TEXT_CASES`, `:440`) and `tests/support/mutation_golden.rs:21` the mutation goldens. `tests/read_contract.rs:729` `contract_enumerations` pins every enumeration in `schemas/v1`. `tests/cli/skills.rs:410` `AUTONOMY` lists every verb with `--prepare`.

## Part A: Definitions

A new library module, `src/factory/` (`pub mod factory` in `src/lib.rs`), with no GPUI dependency (R-1).

**Reading at a tip.** `read_definition_set(repository: &git2::Repository, tip: git2::Oid) -> Result<Option<DefinitionSet>, git2::Error>` walks `.manyhands/factory/` in the tip's tree. It returns `None` when the tree has no `.manyhands/factory` entry. Each entry is read only when it is a blob of mode `100644` at most 256 KiB that is valid UTF-8 (R-2); otherwise the file is listed with one problem (`not_regular`, `too_large` or `not_utf8`) and no parsed content. Entries other than `workflow.toml` and `agents/<name>.md` (a nested directory under `agents/`, a non-`.md` file, a file beside them) are listed with `unexpected_path`, which invalidates nothing (R-3). Every file read carries its path, its bytes and its digest (Part C).

**The workflow.** Parsed with `toml` into a structure with `#[serde(deny_unknown_fields)]` at every level, so an unknown key is a problem (decision 4); a TOML syntax error is `malformed_toml`. Then validated:

| Key | Rule | Problem |
| --- | --- | --- |
| `statuses` | required; non-empty list; each non-empty, no control characters; distinct | `missing_key`, `empty_list`, `invalid_value`, `duplicate_value` |
| `approval` | required; in `statuses` | `missing_key`, `unknown_status` |
| `reserved_statuses` | optional; non-empty list; each in `statuses` | `empty_list`, `unknown_status` |
| `reserved_fields` | optional; non-empty list; each a front-matter key (non-empty, no control character, no `=`) | `empty_list`, `invalid_value` |
| `serves` | optional; non-empty list; each a URL K-7 accepts; distinct after normalisation | `empty_list`, `invalid_url`, `duplicate_value` |
| `[[queue]]` `name` | required; `is_valid_queue`; distinct | `missing_key`, `invalid_queue`, `duplicate_value` |
| `[[queue]]` `owner` | required; `is_valid_identity` | `missing_key`, `invalid_identity` |
| `[actions]` | each key in `statuses`; each value `close` or `notify`; `close` not on a reserved status | `unknown_status`, `invalid_value`, `close_on_reserved` |

`reserved_statuses` naming the approval status, and `reserved_fields` naming a field that is always reserved, are allowed and change nothing (R-6).

**Agents.** The name is the file stem and must match `^[a-z][a-z0-9-]{0,63}$` (`invalid_agent_name`, R-4). The front matter is split by the same rule as F-2 (a copy of the splitter, R-1, since `split_front_matter` is private to `canonical` and returns item problems); no front matter is `missing_front_matter`, unparsable YAML is `malformed_front_matter`, a blank body is `blank_prompt`. Parsed with `deny_unknown_fields`:

| Key | Rule | Problem |
| --- | --- | --- |
| `harness` | required; `^[a-z][a-z0-9-]{0,63}$` | `missing_key`, `invalid_value` |
| `model` | optional; non-empty text, no control characters | `invalid_value` |
| `may_set` | optional; non-empty list; each in the workflow's `statuses` and not reserved | `empty_list`, `unknown_status`, `reserved_status` |
| `take` | required; non-empty list of non-empty mappings | `missing_key`, `empty_list`, `invalid_value` |

**`take` conditions** (K-4, R-7, R-8, R-9):

| Condition | Value | Problem | Into `TakeAlternative` |
| --- | --- | --- | --- |
| `queue` | non-empty list; `is_valid_queue` each | `empty_list`, `invalid_queue` | `filter.queue = PresenceFilter::AnyOf` |
| `status` | non-empty list; each in `statuses` | `empty_list`, `unknown_status` | `filter.status` |
| `type`, `project`, `team` | non-empty list of non-empty text | `empty_list`, `invalid_value` | `filter.ticket_type`, `project`, `team` |
| `assignee` | non-empty list; `is_valid_identity` each | `empty_list`, `invalid_identity` | `filter.assignee = AnyOf` |
| `no_assignee` | `true` only; not with `assignee` | `invalid_value`, `conflicting_conditions` | `filter.assignee = Absent` |
| `priority` | non-empty list of integers 0 to `PRIORITY_MAX` | `empty_list`, `invalid_priority` | `filter.priority` |
| `readiness` | `ready` only | `invalid_value` | `filter.readiness = Some(Ready)` |
| `metadata` | non-empty mapping; each key not owned (`is_owned_key(Ticket, key)`), each value text | `empty_list`, `owned_key`, `invalid_value` | `filter.metadata`, values `Some` |
| `person_commented_since` | `true` only | `invalid_value` | `person_commented_since = true` |
| `changed_since` | an agent name of the same set | `unknown_agent` | `changed_since = Some(name)` |

Every alternative's filter has `readiness: Some(Ready)` whether or not it says so, and `closure` set to open tickets, since the dispatcher never takes a blocked, closed or closing ticket; a filter cannot say "in some queue", so that rule stays Cycle 06's.

**Cross-references.** An agent's checks against the workflow (`unknown_status`, `reserved_status`, `unknown_agent`) run only when the set's workflow parses; when it does not, the agent is listed as not checked, and the set is invalid anyway (Part B).

**Prompts** (K-5, R-10). `PromptTemplate::parse(&str) -> Result<PromptTemplate, Vec<DefinitionProblem>>` reads `{name}` for the seven names, `{{` and `}}` as literal braces; any other `{` or `}` is `invalid_placeholder`, with the offending text in the problem's `key`. `PromptTemplate::render(&self, values: &PromptValues) -> String` substitutes the values as they are given.

**Problems.** `pub struct DefinitionProblem { pub path: String, pub code: DefinitionProblemCode, pub key: Option<String> }`. `key` is the dotted location in the file (`take[1].status`, `queue[0].owner`, `actions.review_ready`), or null. `DefinitionProblemCode` is a closed enum with the codes in the tables above plus `unexpected_path`, `workflow_missing` (agents and no workflow, Part B), `governance_conflict` and `unmatched_url` (Part B). Every code except `unexpected_path` and `unmatched_url` makes its file invalid (R-5).

## Part B: Sets, URLs And Governance

**URLs** (K-7, R-14). `pub struct RepositoryUrl(String)` with `RepositoryUrl::parse(&str) -> Option<RepositoryUrl>`, built on `forge::parse` (F-5) and adding one step: a port of 22 is dropped. The text is `host[:port]/path`. `forge::parse` is unchanged, since its callers build links.

**A registration's URL.** For a registered root: the committed configuration's `publication_remote` at the tip, then that remote's fetch URL in the clone's Git configuration, parsed. No remote named, a remote the clone lacks, or a URL that does not parse gives no URL.

**Sets.** `DefinitionSet` holds the parsed workflow (or its problems), the agents (each parsed or with problems), the files and the set-level problems. A set with agent files and no `workflow.toml` has `workflow_missing` and is invalid. A set is valid when its workflow is valid; each agent is valid on its own (an invalid agent does not stop the others).

**Governance** (K-6). `pub fn governance(sets: &[RegisteredSet]) -> Vec<RepositoryGovernance>` takes, for every registration of one data directory, its root, its URL and its set (or none), and gives each registration one of: `none`; `governed` by one set (its own, or a hub named by the hub's root and URL); `conflict`, naming every set that covers it. A set covers its own registration by root (R-16), and every other registration whose URL is in its parsed `serves`, also when the set is otherwise invalid (R-15). A `serves` URL that matches no registration is an `unmatched_url` problem on the set; two registrations with one URL are both covered by a hub that serves it. Reading a registration's set can fail (a root that is gone, a Git error): that registration's governance is `unreadable` with the failure's code, and it covers nothing (R-31).

**Reading every registration.** `RepositoryService::definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError>` lists the registrations (`list_repositories`, F-13), opens each root with `git2`, reads its URL and its set at the tip: `DefinitionTip::Local` reads `refs/heads/<primary>`, `DefinitionTip::Published` reads the tracking ref (F-13). A registration with no such ref has no set and reads as `unpublished` for `Published`.

## Part C: The Store And Approval

**The factory directory** (K-13, R-11). `pub fn default_factory_directory() -> Option<PathBuf>` is `directories::BaseDirs::new()?.data_local_dir().join("manyhands-factory")` (`~/.local/share/manyhands-factory` on Linux). The CLI resolves `MANYHANDS_FACTORY_DIR` as `startup::data_directory` resolves `MANYHANDS_DATA_DIR` (empty is `invalid_path`, relative is joined to the working directory) and passes the result to the service with `RepositoryService::with_factory_directory(self, Option<PathBuf>) -> Self` (R-11). The library never reads the variable and never creates the directory.

**The store** (R-12). `pub struct FactoryStore` opens `<dir>/store.sqlite3` with `rusqlite`, `busy_timeout` and `journal_mode=WAL` as `open_registry` does, and migrates as the registry does (check, then `TransactionBehavior::Immediate`, check again, create):

```sql
CREATE TABLE store_migrations (name TEXT PRIMARY KEY);
CREATE TABLE definition_approvals (
  source TEXT NOT NULL,
  path TEXT NOT NULL,
  digest TEXT NOT NULL,
  content BLOB NOT NULL,
  approved_at TEXT NOT NULL,
  approved_by TEXT NOT NULL CHECK (approved_by IN ('write', 'approve')),
  PRIMARY KEY (source, path)
);
INSERT INTO store_migrations (name) VALUES ('definition_approvals');
```

`FactoryStore::open_existing(dir) -> Result<Option<FactoryStore>, FactoryStoreError>` gives `None` when the directory is absent; `FactoryStore::open_or_create(dir)` creates the file (mode 0600 on Unix, set before the first write) when the directory exists and fails when it does not. Cycle 06 adds its tables as further named migrations.

**Digests** (R-13). `pub struct DefinitionDigest([u8; 32])`, the BLAKE3 hash of the file's bytes, shown as 64 lowercase hexadecimal characters, so `b3sum` gives the same text.

**Approval** (decision 1, R-14). `FactoryStore::approved(&self, source: &RepositoryUrl, path: &str) -> Result<Option<Approval>, _>` and `FactoryStore::approve(&self, source, path, digest, content, by: ApprovedBy, at: OffsetDateTime) -> Result<(), _>`, which replaces the row: one version per file. `pub fn waiting(store: Option<&FactoryStore>, source: &RepositoryUrl, files: &[DefinitionFile]) -> Result<Vec<WaitingFile>, _>` gives each file present whose digest differs from its approval or has none; an absent store means every file waits. A `WaitingFile` holds the source, path, digest, the approved digest (or none), and the unified diff.

**The diff** (R-30). `git2::Patch::from_buffers` from the approved content (or empty) at `a/<path>` to the tip's content at `b/<path>`, three lines of context, as text from `Patch::to_buf`.

## Part D: The Writes

**Commands** (R-18). Four new commands in `commands!` (F-7): `AgentAdd => "agent add"`, `AgentSave => "agent save"`, `QueueAdd => "queue add"`, `QueueSave => "queue save"`. In every total table they take `remote select`'s row except: `setup_gate` `Refused`; `publication_gate` `Carries`; `needs_confirmation` false. They share one binding, `DefinitionWriteBinding` in `src/repository/mutation/bind/definition.rs`, over `pub struct DefinitionWriteInput { pub repo: PathBuf, pub write: DefinitionWrite }`, where `pub enum DefinitionWrite { AgentAdd(AgentFields), AgentSave { name, observation, patch: AgentPatch }, QueueAdd { name, owner }, QueueSave { name, owner } }`. The binding's `fields` feed the request digest with every input field (R-18).

**Before acceptance** (the binding's `prepare`; a refusal keeps no request record): the setup gate (`setup_pending`); the root resolved; the committed configuration at HEAD read, and `pull_request_mode` when it is in pull-request mode (R-19); the input checked for form (`invalid_input`).

**The domain step**, `RepositoryService::write_definition_recorded`, in the order of K-8's table, under the repository lease and a local journal like F-6's:

1. The configuration valid (`invalid_configuration`), not in pull-request mode (`pull_request_mode`, R-19), the primary checked out (`wrong_branch`).
2. The one path clean: its HEAD blob, its Git index entry and its working-tree file agree (`worktree_not_clean`). This is F-6's check made to take a path, `ensure_path_clean(repository, root, path, operation)`; `ensure_configuration_path_clean` becomes a call of it (R-20).
3. The base: the path's bytes at HEAD, or none. `agent save` compares the input's `observation` with the base's digest (`external_change`) and needs a base (`path_not_found`); `agent add` of a present file answers `already_applied` when the new bytes equal it and `occupied_path` otherwise; `queue add` and `queue save` need `workflow.toml` (`path_not_found`), `queue add` of a present queue answers `already_applied` with the same owner and `occupied_path` with another; `queue save` of an absent queue is `path_not_found`.
4. The new bytes, by a pure function `apply_definition_write(base: Option<&[u8]>, write: &DefinitionWrite) -> Result<Vec<u8>, DefinitionWriteRefusal>`: an agent file in canonical form (R-24); a queue edit through `toml_edit` 0.22 that changes one `[[queue]]` table or appends one (R-24). Bytes equal to the base answer `already_applied`.
5. The new file checked (Part A) against the set at HEAD with the new file in place; any problem of the new file itself is `invalid_input`, and problems elsewhere in the set do not refuse.
6. The identity, resolved as ticket saves resolve it, over the effective configuration (`identity_required`, R-21).
7. Write the file (`replace_bytes_atomically`), journal step written; build the tree from HEAD with the one blob, commit with message `Add agent <name>`, `Change agent <name>`, `Add queue <name>` or `Change queue <name>` (R-22); on a failed commit restore the old bytes; journal step committed; update the Git index entry for the path alone (R-20); hand off the index refresh as F-6 does.
8. Approval by write (Part C, K-10, R-25): when the service has a factory directory, the registration a URL, and the base's digest is absent or equals the approved digest, `FactoryStore::open_or_create` and `approve(…, ApprovedBy::Write, now)`. `data.approval` says which of K-10's four it was.

**Design checkpoint** (plan Task 5). Steps 2, 7 and the journal's resume are new code shaped on F-6; Task 5 is test-first, and its tests are shown to the controller before Task 6 builds on it: the clean-path check, the one-path commit leaving other staged and unstaged changes alone, the restore on a failed commit, a resume after each journal step, and replay.

**The data** (`schemas/v1/definition_write.schema.json`): `{ type: "definition_write", path, name, change: "added" | "changed", digest, approval: "recorded" | "waiting" | "unrecorded" | "not_applicable" }`; `commit_oid` is in the envelope's effects as other local writes give it. `already_applied` gives the same data with `change` null.

**Inputs** (`schemas/input/v1/`): `agent_add.schema.json` (`name`, `harness`, `take`, `body` required; `model`, `may_set` optional), `agent_save.schema.json` (`name`, `observation` required; `harness`, `model`, `may_set`, `take`, `body` optional; `model` and `may_set` take `null`), `queue_add.schema.json` and `queue_save.schema.json` (`name`, `owner`). `take` is an array of open objects in the schema, since the checker supports no `oneOf`, and is checked by the library (R-7).

## Part E: The Reads

**`agent list --repo`** (K-11). `RepositoryService::agent_list(&self, repo: &ResolvedRepository) -> Result<AgentListDto, ReadError>`: the set at the root's local primary tip, each file with `path`, `digest`, `published` (Part E, below) and `problems`; the workflow's `statuses`, `approval`, `reserved_statuses`, `reserved_fields`, `serves` (normalised), `queues` and `actions` when it parses; each agent's `name`, `harness`, `model`, `valid`; `governance` of the root in the data directory in use (Part B, `Local`), and `covers`: the registrations the set governs or contests. No set at the tip gives an empty list and `governance` as computed.

**`agent show --repo --name`**: one agent's `name`, `harness`, `model`, `may_set`, `take` (as written, normalised to lists), `body`, `digest`, `observation` (the digest's text, R-23), `published` and `problems`. An absent agent is `path_not_found`.

**`agent check --repo`**: `{ valid, problems }` for the set and the root's governance (a conflict is a `governance_conflict` problem naming the other sets' roots); always `ok`.

**`published`** (decision 3, K-11): true when the file's blob ID at the local tip equals its blob ID at the published primary, false when it differs or is absent there, null when the registration has publication off, no publication remote, or no tracking ref.

**`queue list`** (K-12, R-28, R-29). `RepositoryService::queue_list(&self) -> Result<QueueListDto, ReadError>`: over `list_repositories`, for each registration its governing workflow (`Local` tip) and its tickets that are not closed (`list_tickets_ordered` with the closure filter for open tickets); each queue name appears once, with per repository `root`, `declared` (whether its governing workflow names the queue), `owner` (or null) and `open` (the count). A registration that fails to read is listed under `unreadable` with its code.

**`queue show --name`**: `RepositoryService::queue_show(&self, name: &str) -> Result<QueueShowDto, ReadError>`: the open tickets in the queue from every registration, merged in ready order (F-14's order, compared across repositories: no priority last, then priority, then ID), each with `root`, `id`, `slug`, `title`, `status`, `readiness`, `priority`, `assignee`, `worker` and `closing`; and per repository the owner. A name that fails `is_valid_queue` is `invalid_input`.

**The desktop's read** (scope item 7, R-17). `RepositoryService::declared_queue_names(&self, repo: &ResolvedRepository) -> Result<Vec<String>, ReadError>`: the queue names of the workflow or workflows covering the root (`Local` tip), sorted and without duplicates, empty when there are none. It does no I/O beyond Git reads and the registry, so the desktop can call it off the UI thread. Cycle 02's draft plan (managed design `01M94603H1QT04Y4W3KBEKBPCZ`, Part D item 5) rebuilds the ticket details' `Suggestions` every frame in `ItemPane::take_loaded_tickets` (`src/desktop/view/item/sheet/fields.rs`), so the names must already be loaded: the wiring is a background read of `declared_queue_names` whose result the workspace keeps beside its loaded `Tickets`, and a call of `suggestions.add(Field::Queue, Some(name))` per name in that method. If Cycle 02 merged before Task 8 starts, Task 8 does that wiring; otherwise Cycle 02 does (its ticket's rule).

## Part F: `factory approve`

`factory approve [--digest <d>]` (K-14, R-26) takes no `--repo`. The CLI opens a second service over `<factory directory>/data` (the factory's own data directory, whatever `MANYHANDS_DATA_DIR` says) and the store with `open_existing`.

- **Listing**: when `<factory directory>/data` holds no registry file there are no registrations, and the CLI creates none; otherwise `definition_sets(Published)` over the factory's data directory; for each registration with a URL and a set, `waiting` over the set's files; one entry per waiting `(source, path)` with `source`, `path`, `digest`, `approved_digest`, `diff` and `roots` (the registrations whose sets hold it); registrations without a published primary or a URL listed under `unread` with the reason. No factory directory: `factory_directory` `{ path, exists: false }` and an empty list. Answers `ok`.
- **Approving** `--digest <d>`: the same listing, then `approve(…, ApprovedBy::Approve, now)` for every entry whose digest is `d`, and the list of approved entries. No entry with `d`, but a file at a tip whose approved digest is already `d`: `already_applied`. Neither: `invalid_input`. No factory directory: `path_not_found`.

It is catalogued as `Kind::Read`, as `request cancel` is (F-8), keeps no request record, and is not a command of the mutation boundary (R-26).

## Part G: The Library Surface For Cycles 05 And 06

Public from `manyhands::factory`: `Workflow` (with `is_reserved_status`, `is_reserved_field`, `action_for(status) -> Option<Action>`), `QueueDefinition`, `Action`, `AgentDefinition`, `TakeAlternative { filter: TicketFilter, person_commented_since: bool, changed_since: Option<String> }`, `PromptTemplate`, `PromptValues`, `DefinitionSet`, `DefinitionFile`, `DefinitionProblem`, `DefinitionProblemCode`, `DefinitionDigest`, `RepositoryUrl`, `RegisteredSet`, `RepositoryGovernance`, `governance`, `read_definition_set`, `FactoryStore`, `Approval`, `ApprovedBy`, `WaitingFile`, `waiting`, `default_factory_directory`. From `RepositoryService`: `definition_sets(DefinitionTip)`, `with_factory_directory`. Cycle 06 evaluates `TakeAlternative` (it needs `TicketFilter::matches`, or a public wrapper it adds) and the two factory conditions; Cycle 05 reads `Workflow`.

## Part H: Registrations And Shapes

**Catalog** (R-27). Ten `CommandSpec` literals, `Availability::Available("C5")`: `agent add`, `agent save`, `queue add`, `queue save` (`Kind::Mutation { confirmed: false, input: Required }`, options `MUTATION_INPUT`); `agent list`, `agent check` (`Kind::Read`, `--repo`); `agent show` (`Kind::Read`, `--repo`, `--name` required); `queue list` (`Kind::Read`, `--repo` refused); `queue show` (`Kind::Read`, `--repo` refused, `--name` required); `factory approve` (`Kind::Read`, `--repo` refused, `--digest` optional). New `OptionSpec`s `NAME` and `DIGEST`.

**CLI module.** `src/bin/manyhands-cli/factory.rs` (a `#[path]` line in `src/bin/manyhands-cli.rs`) with the ten handlers; `dispatch.rs` arms; human renderers in `human.rs` for the reads (the agent list as a table, `factory approve` printing each diff) and the generic mutation renderer for the writes.

**Result code.** `PullRequestMode => "pull_request_mode", Some(FailureClass::Blocked), "This repository works by pull requests; the command needs a direct repository."`, appended after `publication_off` in every ordered list, as F-10's commits did; an explicit arm in `outcome.rs`'s recovery match (no recovery action).

**Schemas** (`schemas/v1/`): `agent_list`, `agent_show`, `agent_check`, `queue_list`, `queue_show`, `factory_approve` (one schema, with `type` `factory_approval_list` or `factory_approval`), `definition_write`, and a shared `definition_problem`. All closed, every property required (the rule `every_published_object_is_closed_and_requires_all_its_properties` enforces), nullable members typed with `null`. New enumerations: `DefinitionProblemCode`, governance `state` (`none`, `governed`, `conflict`, `unreadable`), `approval` (K-10), `change`, `action` (`close`, `notify`), each pinned in `contract_enumerations`.

**Goldens.** `tests/fixtures/cli_v1/`: `agent_list.json`, `agent_show.json`, `agent_check.json`, `queue_list.json`, `queue_show.json`, `factory_approve_list.json`, `factory_approve.json`, and `agent_list_text.txt`, `factory_approve_list_text.txt`. `tests/fixtures/mutation_v1/`: `agent_add.json`, `agent_save.json`, `queue_add.json`, `queue_save.json`, `agent_add_pull_request_mode.json`.

## Testing

Each test is at the cheapest layer that catches its regression (AGENTS.md); no SSH case, since nothing here touches a transport.

- **Library unit tests** (`src/factory/*_tests.rs`), table-driven: workflow rules (A1), agents, `take` and prompts (A2), URLs and governance (A3, registrations in a temporary data directory with local `git2` repositories), the store and waiting (A4, a temporary factory directory, an injected `OffsetDateTime`), `apply_definition_write` (pure, one table), approval by write (A6).
- **The write path** (`src/repository/definition_write_tests.rs`, library): Task 5's design-checkpoint tests.
- **CLI, `cli` target**: a new module `tests/cli/factory.rs` (`#[path]` line in `tests/cli.rs`): the writes (A5), the reads (A7), `factory approve` (A8). A published primary is made by writing `refs/remotes/origin/<primary>` in the fixture, with no fetch. `cli_environment` gains `MANYHANDS_FACTORY_DIR` handling (E-16).
- **Shared conformance** (`tests/support/conformance.rs`, `tests/mutation_replay/conformance.rs`): a row per new command for replay, `request_mismatch`, refusal without a record and `not_confirmable` (E-11).
- **Contract tests**: the named edits below.

## Named Edits To Pre-Existing Tests

Each is an addition for the new verbs, code or shapes; none weakens an assertion. Line numbers are at `ced86d39`.

- E-1. `src/bin/manyhands-cli/catalog_tests.rs` `DESIGN` (`:3`): the ten verbs under `C5`.
- E-2. `catalog_tests.rs` `catalog_repository_rules_and_planned_metadata_match_the_design` (`:148`): `queue list`, `queue show` and `factory approve` refuse `--repo`.
- E-3. `tests/cli/inventory.rs`: `taking.len()` 24 to 28 (`:571`); `NO_INPUT` (`:35`) gains the six verbs without input.
- E-4. `inventory.rs`: `mutating.len()` 48 to 52 (`:466`).
- E-5. `inventory.rs`: `catalogued.len()` 85 to 95 (`:484`).
- E-6. `inventory.rs` `DATA` (`:109`): ten entries.
- E-7. `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt`: regenerated (`MANYHANDS_UPDATE_GOLDEN=1`).
- E-8. `tests/support/cli.rs` `CLI_CASES` (`:217`) and `CLI_TEXT_CASES` (`:440`), `tests/support/mutation_golden.rs` `CASES` (`:21`): the new goldens.
- E-9. `tests/read_contract.rs` `contract_enumerations` (`:729`): the new enumerations, and the `code` enumeration gains `pull_request_mode`.
- E-10. `tests/mutation_contract.rs` `DATA_ROOTS` (`:1615`): 81 to 82 (`definition_write`).
- E-11. `tests/support/conformance.rs` `HOMES` (`:59`): 50 to 54, homed in the replay target; rows in `tests/mutation_replay/conformance.rs`.
- E-12. `src/repository/mutation/command.rs` tests (`:913`, `:963`, `:1291`, `:1378`): a row per new command.
- E-13. `src/results_tests.rs` `DESIGN_CODES` (`:34`): 76 to 77, and the message list.
- E-14. The exit and audit tables Cycle 03's `0631cd02` touched for `publication_off` (`tests/cli/exits.rs`, `tests/cli/collaboration_exits.rs`): `pull_request_mode`'s row and counts, by the same rule.
- E-15. `tests/cli/skills.rs` `AUTONOMY` (`:410`): the four writes.
- E-16. `tests/support/cli.rs` `cli_environment` (`:88`), in Task 6: removes `MANYHANDS_FACTORY_DIR`, and sets it to the environment's own temporary directory when a test asks (a new `CliEnv` member).
- E-17. Any other test that enumerates commands, codes or schemas and fails at Task 0's sweep or at the gate: logged in the ledger as E-17 onward with its reason.
- E-18. If Cycle 02 merged first: its queue-suggestion test gains the definitions' source.

## Document Amendments

- D-1. **CLI contract**: taxonomy rows for the ten verbs and the new counts (95 verbs, 52 mutating, 28 input-taking); the four writes' inputs and data; the reads' data; `pull_request_mode` after `publication_off` in every ordered code list; `--repo` refused for `queue list`, `queue show` and `factory approve`; the setup gate (`Refused`) and publication gate (`Carries`) rows; `MANYHANDS_FACTORY_DIR`.
- D-2. **Canonical content schema**: `.manyhands/factory/` holds tracked definition files that are not items, not indexed and not validated as items; an agent file must not carry `manyhands_managed`.
- D-3. **Implementation Queues RFC**: a dated amendment to "Definitions" recording decisions 1 to 3 and 5, and the `readiness` rule.
- D-4. **Implementation Queues PRD**: an amendment note on `MH-AGENT-001` and `MH-AGENT-003`: `serves` is per set (RFC decision 9).
- D-5. **API audit** (`docs/research/wave-03-api-audit.md`): the new code's rows and counts, as `0631cd02` did.
- D-6. **Skills**, both trees (`skills/` and `.agents/skills/`): the autonomy reference puts the four writes under "show the person first", `factory approve --digest` under "hand to the person", and the reads under "run alone".

## Rulings

- R-1. `src/factory/` in the library, reads as `RepositoryService` methods in `src/repository/read/factory.rs`, the write binding in `src/repository/mutation/bind/definition.rs`; the front-matter splitter copied rather than made public, since `canonical`'s returns item problems. Cost if wrong: a later refactor joins the two splitters.
- R-2. Only mode `100644`, at most 256 KiB, UTF-8. Cost: an executable definition file is refused until its mode is fixed.
- R-3. `unexpected_path` is reported and invalidates nothing. Cost: a misplaced agent file (`agents/x/y.md`) is reported, not run.
- R-4. Agent and harness names `^[a-z][a-z0-9-]{0,63}$`. Cost: a name with capitals or underscores is invalid.
- R-5. One closed problem enum, file-scoped; `unexpected_path` and `unmatched_url` do not invalidate. Cost: a new problem is a new enum value (non-breaking under the contract's rule).
- R-6. Reserving an always-reserved status or field is allowed. Cost: none beyond a redundant line.
- R-7. List conditions take lists only, no scalar shorthand; `take` is checked by the library, not the input schema. Cost: `status: open` is invalid; it must be `status: [open]`.
- R-8. `metadata` conditions are text equality (`MetadataMatch` with `Some`); there is no "key present" form. Cost: matching on a key's presence needs a later addition.
- R-9. `readiness` takes `ready` only. Cost: none, since the dispatcher never takes a blocked ticket.
- R-10. Placeholders: the seven names, `{{` and `}}`; anything else is a problem. Cost: a prompt with literal braces must double them.
- R-11. The factory directory: `MANYHANDS_FACTORY_DIR`, else `BaseDirs::data_local_dir()/manyhands-factory`; the library takes it from the service. Cost: on macOS and Windows the default sits under the platform's local data directory, which the RFC did not name.
- R-12. The store's schema above; Cycle 06 adds named migrations. Cost: a schema change in Cycle 06 is a migration, not an edit.
- R-13. BLAKE3 of the bytes, no domain prefix. Cost: a format change later invalidates every approval.
- R-14. Approval keyed by the normalised URL text and the path. Cost: changing a repository's remote URL makes every file wait again.
- R-15. A set whose workflow parses covers by `serves` even when invalid. Cost: a broken hub pauses its repositories until fixed, by intent.
- R-16. Own coverage by registration, not by URL. Cost: none found; two clones of one URL do not contest each other.
- R-17. `declared_queue_names`, wired by whichever of Cycles 02 and 04 lands second. Cost: one small extra task if Cycle 02 lands first.
- R-18. Four commands, one binding, run alone, setup gate `Refused`, publication gate `Carries`. Cost: none known.
- R-19. `pull_request_mode` checked before acceptance from HEAD's configuration, and again under the lease. Cost: none known.
- R-20. One path clean, one path committed, one Git index entry updated; `ensure_configuration_path_clean` becomes a call of the path version. Cost: a staged change to the same path refuses the write (`worktree_not_clean`).
- R-21. The identity as ticket saves resolve it (effective configuration), not `remote select`'s local configuration only. Cost: a commit made with a global identity, as saves already are.
- R-22. Commit messages `Add agent <name>`, `Change agent <name>`, `Add queue <name>`, `Change queue <name>`. Cost: none.
- R-23. `agent show`'s `observation` is the file's digest text. Cost: a save after a change and a change back is accepted, since the content is what was read.
- R-24. Agent files written whole in the order `harness`, `model`, `may_set`, `take`, then the body; `workflow.toml` edited with `toml_edit` 0.22 (already in the lock, now a direct dependency). Cost: front-matter comments lost on `agent save` (Known Limits).
- R-25. Approval by write attempted once, after the commit; a re-entered request answers `unrecorded`. Cost: after a crash in that window the operator approves with `factory approve`.
- R-26. `factory approve` outside the mutation boundary, like `request cancel`. Cost: no replay record; approving twice is `already_applied`.
- R-27. Every new verb tagged `C5`, built as a `CommandSpec` literal. Cost: the tag no longer names a Cycle; no test counts `C5`.
- R-28. The queue reads list an unreadable registration with its code and carry on. Cost: none known.
- R-29. Open means not closed; closing tickets are listed and marked. Cost: none known.
- R-30. Unified diff with three lines of context through `git2::Patch`. Cost: none known.
- R-31. A registration whose set cannot be read is `unreadable` and covers nothing. Cost: a hub that cannot be read stops governing until it can.

## Known Limits

The Cycle document's Known Limits.

## Unverified

- Whether a commit touching only `.manyhands/factory/` needs the index refresh hand-off F-6 makes. Task 5 keeps it and its test shows whether the index reads current after the write.
- Whether `src/desktop/` has total matches over `Command` that the four new commands reach; the compiler finds them at Task 6.
- The exact rows Cycle 03 added to `tests/cli/exits.rs` and `collaboration_exits.rs` for `publication_off`; Task 5 reads them and follows the same rule (E-14).

## Design Checkpoint Obligations

Task 5 (the write path) is test-first and stops for a design checkpoint: its tests and the domain step's shape are reviewed on the most capable model before Task 6 puts it behind the mutation boundary and the CLI.

## Alternatives Rejected

- **Flags instead of JSON input** for the writes: an agent's prompt is a body, and the contract gives bodies no argument channel.
- **Every approved version stays approved**: decision 1.
- **Approval by every write**: decision 2.
- **Reads at the published primary only**: decision 3.
- **Ignoring unknown keys**: decision 4.
- **`invalid_configuration` for the pull-request refusal**: decision 5.
- **Workflow verbs**: decision 6.
- **Approvals in the Manyhands registry**: the RFC keeps the store out of every data directory.
- **The Git blob ID as the digest**: SHA-1, not what `b3sum` or any other Manyhands digest uses.

## Risks

- **Hand-kept counts and tables.** Cycles 01 and 03 found several only at the gate. Task 0 sweeps for every test that enumerates verbs, codes, schemas and goldens, and the plan names each (E-1 to E-16).
- **Cycle 02 running beside it.** The two share no files except possibly the skills; whichever merges second reruns the targets both changed.
- **The trust rules of approval.** A fault could approve content nobody reviewed. Decisions 1 and 2 are each a library test row, and the final review is asked to attack them.
- **`serde_yaml` is deprecated upstream.** It is the only YAML parser in the tree; this Cycle adds no other.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | `split_front_matter` is private and returns item problems | ruling | R-1 | F-2 |
| Planning research | `forge::parse` keeps port 22 | ruling | `RepositoryUrl` drops it | F-5 |
| Planning research | `ensure_configuration_path_clean` is hard-wired to one path | ruling | R-20 | F-6 |
| Planning research | `available()` tags reads `C1`, which counted tests pin | ruling | R-27 | F-8 |
| Planning research | No mode refusal exists | decision | Cycle decision 5 | F-9 |
| Planning research | `MANYHANDS_FACTORY_DIR` unread; tests do not isolate it | ruling | R-11, E-16 | F-12 |
| Planning research | `toml` drops comments on rewrite | ruling | R-24 | F-11 |
