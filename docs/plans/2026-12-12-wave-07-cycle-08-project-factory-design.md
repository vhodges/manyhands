---
id: 01M9N9C7Z6RTP0WJ4SBKADQ9WK
title: 'Wave 07 Cycle 08 Design: This Project''s Factory: Definitions, Skills And Checks'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08 Design: This Project's Factory: Definitions, Skills And Checks

Ticket: vh-pv168 (`01M91AMDW6D69V6X1Z3MVZVDBR`). Cycle document: [Cycle 08](../Cycles/wave-07-cycle-08-project-factory.md). Plan: [Cycle 08 implementation plan](2026-12-12-wave-07-cycle-08-project-factory-implementation.md).

Status: **approved**, 2026-12-12 (decision 12): revision 3 (Cycle document `6ab5ef73`, design `efd73779`, plan `b156b588`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for Task 1's design checkpoint and the final review (decision 14). Implementation: authorized, 2026-12-12 (decision 16). Named edits E-1 to E-13 are approved, and in advance any edit that only adds this Cycle's names, fields, rows or configuration to what a test pins (decision 13); any other edit to an existing test stops for the owner. Nothing has been run yet. The Cycle document's revision history says what each revision changed.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-12 is built on Cycles 07 and 07b. It adds no verb, no result code, no data root and no `factory.toml` problem code; it adds one `factory.toml` key, one probe, two kinds of `factory check` row, two public library reads, four settings in a worker's clone, the definition files, a skill section, a skill and an AGENTS.md section. A finding that would change the contract, a decision or acceptance goes to the owner.

## Conventions

- File and line references are to the branch at `42201e93` (main `2ea99834`).
- "The scratch harness sandbox" is the harness-shaped sandbox of `ScratchWorker::spec` (`src/factory/host.rs:1900`), in which `factory check`'s `network` check and probes run, and `factory run`'s start check with them.
- "Real" marks a test that starts real sandboxes through `sandbox_support` and fails, not skips, under Devenv.
- "The primary" is the repository's primary branch: `main` here, and `refs/heads/main` in a worker's clone.
- Ruling numbers R-n are this design's; another Cycle's are named with it.

## Baseline Facts

F-1. `CheckState { Ok, Failed, Missing, Skipped }` (`src/factory/check.rs:66`); `Check { name: &'static str, state, reason: String }` (`:97`); `CheckReport { ready, checks }` with `ready` true when every check is `Ok` (`:105-116`) and `first_problem()` (`:120`). The sandbox rows are `LEADING` (`:39`: `bwrap`, `pasta`, `ip`, `nix_daemon`, `sandbox_paths`, `sandbox`, `network`) then `PROBES`; `skipped_after` (`:188`) pads the rest with `Skipped`. Harness rows are a separate list, `HarnessCheck { name: String, state, reason }` (`:130`), from `machine_harness_checks` (`:168`) and `harness_checks` (`:607`); `a_harness_is_usable` (`:155`).

F-2. The CLI's `answer_check` (`src/bin/manyhands-cli/dispatcher.rs:2323`) and `factory_check` (`:2396`) build `CheckInput` from the operator's service: `data_directory` is `service.data_directory()` (`:2361`), and `<factory>/data` is never opened. `CheckEnvironment` (`:2254`) injects `path`, `passed`, `home`, `program`, `nix`, `run` and `harnesses`. `FactoryCheckDto { ready, checks }` (`:2273`); `check_data` (`:2287`) sets `ready: report.ready && a_harness_is_usable(harnesses)` (`:2289`) and lists the sandbox rows then the harness rows; `check_text` (`:2308`) writes one line per row.

F-3. `factory run`'s start check (`sandbox_settings`, `dispatcher.rs:611`) runs the check through an injected `start: &mut dyn FnMut(&CheckInput) -> CheckReport` (`:616`) and refuses on `report.first_problem()` (`:647-649`), by the failed row's name (`refusal_of`, `:589-600`): every row of `CheckReport`, so every probe, is part of it. The binary's `the_production_sandbox_check_names_only_the_check_that_failed` (`dispatcher_tests.rs:3271`) pins this, a table that captures the start closure's input and checks the returned settings.

F-4. `PROBES: [&str; 11]` (`src/factory/stage.rs:55`). `ProbeTargets` (`:72-113`) is `#[serde(default)]` with a hand-written `Default` (`:115-137`); `nix_store` and `nix_daemon` are `Option<bool>`. The runner (`:838-877`) zips `PROBES` with two eleven-element arrays, `ran` and `findings`, so a twelfth name without twelfth entries compiles and reports "the probe did not report". The `nix_store` probe checks that the daemon's socket is there exactly when expected (`:1190-1204`). Off Linux every probe reports `ran: false` (`probe`, `:174-195`). `factory check` fills the targets in `probe_targets` (`src/factory/check.rs:1118`, `nix_daemon: Some(nix_mounted)`); `probe_check` (`:789`) answers `failed` for a probe that did not run, and `ok_reason` (`:807`) gives each probe's passing reason. `a_weakened_sandbox_shows_its_hazards` (`check_tests.rs:270`) runs the probe stage in a scratch sandbox built to differ from its targets.

F-5. `FactoryConfig.nix_daemon: bool` (`src/factory/config.rs:140`), false in `without_file` (`:147-159`); parsed at `:1114` by `Reader::nix_daemon` (`:1752-1758`, `wrong_type` for another type); the template's two lines (`:86-87`). `FactoryConfig` literals: `config.rs:148`, `:1129`, `config_tests.rs:81`, `:109`.

F-6. `SandboxSpec` (`src/factory/sandbox.rs:379-412`) has `nix_daemon: bool` (`:393`). `bwrap_arguments` (`:663`) binds `--dev /dev` at `:717`, before `--tmpfs /tmp` (`:718`) and `/run`, the program, the read-only paths and the masks; the per-shape mounts follow, the `Harness` arm at `:752-766`. A bind placed before `--dev /dev` would be hidden by it. Every harness sandbox runs under pasta (`:486-507`), which itself needs the host's `/dev/net/tun`. Full `SandboxSpec` literals: `host.rs:1014` (`spawn_stage`), `host.rs:1900` (`ScratchWorker::spec`), `login.rs:678`, `login_tests.rs:944`, `host_tests.rs:2774`, `sandbox_tests.rs:376` (`the_arguments`) and `the_environment`'s `spec_with` (`sandbox_tests.rs:1394`); struct-update literals in `sandbox_tests.rs` take the field from their base. `sandbox.rs` carries a module-wide `expect(dead_code)` off Linux (`:13`).

F-7. `nix_daemon` reaches a run through `sandbox_settings` (`dispatcher.rs:678`), `SandboxSettings.nix` (`host.rs:109`), `SandboxHost::new` (`:173-188`) and `spawn_stage` (`:1022`); the scratch sandbox through `ScratchBuild.nix_daemon` (`host.rs:1785`). Literals: `SandboxSettings` at `dispatcher.rs:659`, `dispatcher_tests.rs:1587`, `end_to_end_tests.rs:1194`, `host_tests.rs:331`, `sandbox_support.rs:121`; `ScratchBuild` at `host.rs:2117`, `check.rs:428`, `:571`, `check_tests.rs:286`; `CheckInput` at `dispatcher.rs:633`, `:2363`, `check_tests.rs:102`; `ProbeTargets` at `stage.rs:117`, `check.rs:1118`, `stage_tests.rs:1425`; `CheckEnvironment` in the binary's shared helper `check_with` (`dispatcher_tests.rs:1048`).

F-8. `factory status` opens the factory's data service only when `data/manyhands.sqlite3` is a file (`src/factory/status.rs:356-360`, `REGISTRY_FILE` at `src/repository.rs:179`) and the store with `FactoryStore::open_existing`, then calls `survey_at` (`status.rs:361-367`). `RepositoryService::open_at` creates the directory, migrates the registry and audits its unfinished records (`src/repository.rs:5833-5856`). `factory setup` makes `<factory>/data`, `clones` and `logs`, creates `store.sqlite3` and the registry (`src/factory/setup.rs:423-508`).

F-9. `survey_at(service, store, config, directory, now, harnesses) -> Result<Survey, DispatcherError>` (`src/factory/dispatcher.rs:493`) takes no lock and fetches nothing; its reads are read sessions, and its only writes are `open_at`'s migration and audit and SQLite's WAL files. `Survey.serving: Serving { skipped, paused, serves }` (`src/factory/pause.rs:149-157`). `PauseReason` (`pause.rs:54`): `conflict`, `unreadable`, `incomplete`, `hub_pull_request`, `workflow_missing`, `workflow_invalid`, `workflow_waiting`, `workflow_hidden`, `agent_invalid`, `agent_waiting`, `agent_hidden`, `harness_unavailable`. `SkipReason`: `clone_missing`, `not_registered`, `clone_changed`, `ci_unconfirmed`, `not_set_up`, `pull_request_mode`, `recovery_required`. An agent of `factory.toml` that the set does not define is neither served nor paused (`pause.rs:261`). The runnable harnesses come from the CLI's `runnable_set` (`dispatcher.rs:566`).

F-10. `RepositoryService::list_shared_keys` (`src/repository/keys/registry.rs:332`) gives `SharedKeyRegistration` with `private_key_path`, `private_source_state` and `selected` (`keys/mod.rs:89`). `private_source_state` is the value stored at registration (`registry.rs:135`), read back without opening the key file (`:1010-1013`); `private_key_source_state(path)` (`:897`) reads it fresh, from the file's metadata only (a file of mode 000 reads `Available`). `source_may_need_passphrase(path)` (`keys/inspection.rs:224`, `pub(crate)`) is false only for an OpenSSH key whose cipher is `none`, and true for any other file or a read error (`:218-231`). `agent::lookup(socket, private_key_path)` (`src/repository/transport/agent.rs:102`) asks the agent's socket for its identities and compares, with no remote connection; it knows Ed25519 and ECDSA keys only (`:170-178`) and answers unsupported off Unix (`:115-119`); it is `pub(super)` in the private `mod agent` (`transport/mod.rs:5`). The service keeps `agent_socket` from `SSH_AUTH_SOCK` at `open_at` (`src/repository.rs:5870`); tests set it with `with_agent_socket_for_testing` (`:6536`) and a `FakeAgent` (`transport/fake_agent.rs`, `#[cfg(all(test, unix))]`, `pub(crate)`). `registry_tests.rs` is compiled on every platform (`registry.rs:1349-1351`).

F-11. Host pins: `inspect_host(&SshAuthority)` (`src/repository/read/credentials.rs:259`) answers the pin with `reapproval_required`, or `authority_not_found`, or another error; `reapproval_required` is one marker for the whole data directory, published when a corrupt registry is replaced (`src/repository.rs:5654-5672`, `transport/trust.rs:279`) and copied into every pin (`credentials.rs:298-312`), not a sign that a host's key changed; `SshAuthority { host, port }` (`transport/mod.rs:147`). A remote's endpoint comes from `configured_remote_endpoint(repo, remote, direction)` (`transport/endpoint.rs:14`, `pub(in super::super)`, so visible in `crate::repository`), reading `url` or `pushurl`; it errs for a URL that is not SSH (`:38-50`).

F-12. A definition set is read from a tree by `read_definition_tree(repository, tree)` (`src/factory/read.rs:77`), each blob of mode 100644; `DefinitionSet::is_valid` (`read.rs:57`). `take`'s `queue` condition is not checked against the workflow's queues (`src/factory/take.rs:151-229`). Prompt placeholders are `{ticket}`, `{slug}`, `{title}`, `{repo}`, `{worktree}`, `{agent}` and `{worker}` (`src/factory/prompt.rs`); `{repo}` is the `factory.toml` repository's name and `{worktree}` the ticket's worktree in the worker's clone (`src/factory/run.rs:1598-1603`).

F-13. A worker's clone is `workers/<worker>/repo`, its data `workers/<worker>/data`, the worktree `<clone>/.manyhands/worktrees/<ticket>` (`src/factory/worker.rs:82-96`); worker names may hold spaces (`config.rs:96`). `prepare_worker` (`worker.rs:235-311`) makes the clone from the given refs only (the published primary as `refs/heads/main` and the published ticket branch, `run.rs:1487-1492`), adds no remote, commits as `<worker> <noreply@manyhands.invalid>` (`identity.rs:22-28`) and registers it with publication off. Before a run the dispatcher merges the published ticket branch and the published primary into the ticket's branch (`bring_in`, `run.rs:557`, from `holding`, `:1445`). The harness runs in the worktree (`host.rs:999-1000`) with `/run/manyhands/bin/manyhands-cli` first on `PATH` (`sandbox.rs:188`), `MANYHANDS_DATA_DIR`, `HOME`, `CARGO_HOME`, `CARGO_TARGET_DIR` and the caches set (`sandbox.rs:622-635`), `NIX_REMOTE=daemon` with the daemon (`:595-597`), and outbound network through pasta (`:486-507`). A local-only registration answers `publication_off` for `item sync`, `repo sync`, `poll once`, `ticket close` and the other publishing verbs, and allows `ticket save`, `ticket create` and `comment add` (`src/repository/mutation/command.rs:423-463`). `comment add` takes a `comment_id` (its input schema), and `id new` takes no `--repo` (`src/bin/manyhands-cli/catalog.rs:607`).

F-14. The guard (`src/factory/guard.rs`): every returned branch but the ticket's must be given unchanged or be a new ticket branch, so another branch, or a commit to the primary, is `ref_changed` (`:609-627`); the ticket's tip must descend from what was given, so an amend or rebase is `not_from_given` (`:659-700`); every new commit's author and committer are the worker, with at most two parents from the run, the published ticket branch or the published primary (`:702-777`); under `.manyhands/` only the ticket's `ticket.md` and new comments of the ticket by the worker, with IDs minted during the run, are allowed (`:1201-1430`), and in `ticket.md` the protected keys must equal the given branch's (`queue`, `assignee`, `worker` and `worker_since` always, `priority` when the workflow reserves it, `closed_at`, `closed_by`, `id`, `slug` and the workflow's `reserved_fields`, `:1166-1176`) and the status must be one the agent may set; the title and body are not protected; `.gitattributes`, `.gitmodules` and the forge's CI paths are a person's (`:1434-1481`); a new ticket's branch is built on the primary and holds no reserved field (`:1742-1836`); every new commit is checked, not only the tip (`:1952`). Before packing, links, FIFOs, `shallow`, grafts, alternates, a commit-graph and a configuration include in the clone's `.git` are the worker's fault (`src/factory/pack.rs:607-681`, the refused paths at `:612-620`). Uncommitted work is lost: the next `prepare` removes the clone (`worker.rs:498-504`).

F-15. The built-in harnesses (`src/factory/harness.rs:28-143`): `claude` runs `claude --model <m> -p <prompt> --permission-mode bypassPermissions --output-format stream-json --verbose`; `opencode` runs `opencode run -m <m> --standalone --auto --format json <prompt>`; the model is passed as written. Each built-in's `home_sources` is empty by default (`:61`, `:102`, `:134`).

F-16. `tests/cli/skills.rs`: `DESIGNED_SKILLS` (`:373-385`) and `the_set_is_the_eleven_designed_skills` (`:388-394`); `skill_commands_are_catalogued` (`:215-255`) checks every `manyhands-cli` line of a fenced block against the catalog; `skill_json_examples_match_their_input_schema` (`:258-303`) checks each `json schema=<verb>` block against `schemas/input/v1/<verb>.schema.json` and wants the file to hold that verb's `--input` command (`agent_add`, `agent_save`, `queue_add` and `queue_save` exist); `skill_links_stay_inside_the_set_and_resolve` (`:165-212`) refuses a link from a `manyhands-*` file to anything outside the `manyhands-*` directories; the README test (`:335-370`); `every_mutation_sits_in_one_autonomy_column` (`:469`) checks that each `AUTONOMY` entry (`:410-466`: every verb with `--prepare`, `request cancel` and `factory approve`) has its phrase in its own column of `autonomy.md`'s table row and in no other. `skills/README.md` says "eleven" at `:39` and `:66`. The trees have drifted: six of the eleven skills differ between `skills/` and `.agents/skills/`, among them the overview's `SKILL.md` (minimum CLI version 0.2.2 against 0.2.0) and `references/cli-conventions.md`; `references/autonomy.md` is the same in both at `42201e93`.

F-17. The working-on-a-ticket skill (`.agents/skills/working-on-a-ticket/SKILL.md`, the only copy; `.claude/skills` links to `.agents/skills`) has a normal mode and loop mode (`:23-38`, `:194-222`); its statuses are `implementing`, `waiting` and `review_ready`; its §4 says "Don't fix it, and don't file tickets" of out-of-scope work. AGENTS.md: `:26-27` (the sandbox tests and the loop's box), `:72` (the skill may narrow the fast tier), `:194-196` (the skill's exception to the Dogfooding Workflow).

F-18. Tests that pin what this Cycle extends: `factory::check_tests::NAMES` (18, `:45`) in `the_sandbox_hides_the_host` and `a_check_is_skipped_when_one_it_needs_did_not_pass` (the other two rows over the probes are generic over `PROBES`); `factory::stage_tests::the_probe_sees_the_host` (the `ProbeTargets` literal, the order, every probe ran, the probes that do not run with no target); the binary's `check_with` helper (`dispatcher_tests.rs:1048`, the `CheckEnvironment` literal), `check_answers_before_it_runs_and_reports_what_the_checks_found` (`:1067`, exact data) and `check_is_ready_when_the_sandbox_and_one_harness_pass` (`:1168`, `checks.len() == 1 + harnesses.len()`); `tests/cli/factory.rs::factory_check_without_the_tools` (`:2855`, 24 names, states by index) and `factory_worker_probe_reports_as_its_last_line` (`:2951`, the eleven probe names); the golden `tests/fixtures/cli_v1/factory_check.json`; `factory::config_tests::{the_settings_parse, harnesses_and_sandbox_paths}`; `factory::sandbox_tests::{the_arguments, the_environment}`; `tests/cli/skills.rs`'s `DESIGNED_SKILLS` and `AUTONOMY`.

F-19. `factory setup` sets a factory clone's `gc.auto` to 0 and its `maintenance.auto`, `gc.writeCommitGraph` and `fetch.writeCommitGraph` to false (`src/factory/setup.rs:940-948`); `prepare_worker` sets only the worker's identity and registration (`src/factory/worker.rs:266-300`).

F-20. A close or a sync validates only `docs/**.md`, `.manyhands/tickets/**.md`, `.manyhands/comments/**.md` and files whose front matter says `manyhands_managed: true` (`canonical_tree_sources` and `is_canonical_tree_source`, `src/repository/integration/validate.rs:486-573`), so a ticket branch that adds `.manyhands/factory/` merges like any other file.

## Part A: The `tun` Setting (K-1)

- `FactoryConfig` gains `pub tun: bool`, false in `without_file`. The reader takes `"tun"` as it takes `nix_daemon` (a boolean, `WrongType` otherwise): `Reader::nix_daemon` becomes a boolean reader that names its key, or a twin `Reader::tun`. No new problem code.
- The template gains, after `# nix_daemon = false`:

```text
## Whether a harness's sandbox gets the device /dev/net/tun, so that the agent's own work can start sandboxes with user-mode networking (pasta), as Manyhands' sandbox tests do. An agent can then make network devices in namespaces it owns, and attach to a persistent tun or tap device of this account. The default is false.
# tun = false
```

- `SandboxSettings` and `Config` (`host.rs`) gain `tun: bool`, from `config.tun` in `sandbox_settings`; `ScratchBuild` and `CheckInput` gain `tun: bool`, from `config.tun` at both `CheckInput` literals of the binary (the start check and `factory check`). `SandboxSpec` gains `tun: bool`: `spawn_stage` and `ScratchWorker::spec` set it from their settings for every shape; `login.rs` sets false.
- `bwrap_arguments`' `Harness` arm begins with `if spec.tun { args.bind("--dev-bind-try", TUN_DEVICE, TUN_DEVICE); }`, `TUN_DEVICE = "/dev/net/tun"` (R-1). It follows `--dev /dev` (`sandbox.rs:717`), so the private `/dev` does not hide it. The `Prepare`, `Pack` and `Login` arms ignore `tun`.
- Every literal of F-6 and F-7 gains the field (E-10).
- The setting's path is pinned in the binary's `the_production_sandbox_check_names_only_the_check_that_failed` (E-11): rows with `tun` true and false whose start closure records `input.tun`, and whose returned `SandboxSettings` has the same `tun`; and in `check_is_given_the_sandbox_paths_the_configuration_names` (E-12): `factory check`'s `CheckInput.tun` follows the configuration.

## Part B: The `tun` Probe (K-2)

- `PROBES` gains `"tun"` last (twelve). `ProbeTargets` gains `tun: Option<bool>` (`None` in `Default`); the runner's `ran` and `findings` arrays gain a twelfth entry: `targets.tun.is_some()` and `tun(targets)`.
- `tun(targets)`, inside the sandbox, in safe code (the `terminal` probe's pattern, `stage.rs:1044-1050`): with `Some(true)`, `OpenOptions::new().read(true).write(true).open("/dev/net/tun")` failing is the finding "the tun device cannot be opened"; with `Some(false)`, `fs::symlink_metadata("/dev/net/tun")` succeeding is "the tun device is there". No `ioctl`, so no `unsafe` (Cycle 07's R-2 stands).
- `probe_targets` sets `tun: Some(input.tun)`; `ok_reason("tun")` is "the tun device is there exactly when the settings say". The probe always runs, so it never reports "the probe had nothing to try" (R-2). It is in `factory run`'s start check, as every probe is (F-3, R-3). The module doc's "eleven probes" becomes twelve.

## Part C: The Key Check (K-3)

- **`RepositoryService::selected_key_readiness(&self) -> Result<KeyReadiness, RepositoryError>`**, new and public, in `src/repository/keys/registry.rs` beside `list_shared_keys`, with `KeyReadiness` re-exported from `keys/mod.rs` as the other key types are:

```rust
pub enum KeyReadiness {
    NoneSelected,
    Unreadable,        // the selected key's file is not a file now
    Unattended,        // no passphrase: an OpenSSH key whose cipher is none
    HeldByAgent,       // the agent of `agent_socket` holds it
    NeedsPassphrase,   // it may have a passphrase and no agent holds it
}
```

  It reads the registry's selected row; `Unreadable` when `private_key_source_state(&path)`, read now, is not `Available` (R-21); `Unattended` when `source_may_need_passphrase` is false; otherwise `HeldByAgent` when a new `pub(crate) fn agent_holds(socket: Option<&Path>, private_key_path: &Path) -> bool` in `transport/agent.rs` (`lookup(...).is_ok()`, re-exported `pub(crate)` from `transport/mod.rs`; no `cfg`, since `lookup` answers unsupported off Unix) says so, else `NeedsPassphrase`.
- **`RepositoryService::publication_authorities(&self, root: &Path) -> Result<Vec<SshAuthority>, ReadError>`**, new and public, in `src/repository/read/credentials.rs` beside `inspect_host`: the distinct authorities of the publication remote's fetch and push endpoints (`configured_remote_endpoint`); an error when there is no publication remote or an endpoint is not SSH (R-8).
- **`HostState`**: `Pinned`, `Unpinned` (`inspect_host` answers `authority_not_found`), `Reapproval` (`reapproval_required`: the approvals were reset, F-11) and `Unknown` (`publication_authorities` or `inspect_host` failed otherwise) (R-22). Only repositories of `factory.toml` that the survey does not skip are looked at: K-4 reports the others.
- The row is K-3's table, first finding first. `NeedsPassphrase` is `ok` (decision 8).

## Part D: The Definitions Checks, Setup And `ready` (K-4 to K-6)

- **Facts, gathered with I/O** (`src/factory/check.rs`, outside `mod linux`, since none of it starts a process; every new public item re-exported from `src/factory/mod.rs` as `check`'s are, R-23):

```rust
pub struct SetupFacts {
    pub key: Result<KeyReadiness, ()>,
    /// By `factory.toml` repository name, for each one the survey does not skip.
    pub hosts: Vec<(String, HostState)>,
    pub serving: Result<Serving, ()>,
}
pub fn gather_setup_facts(service: &RepositoryService, store: &FactoryStore, config: &FactoryConfig, directory: &Path, now: OffsetDateTime, harnesses: Option<&BTreeSet<String>>) -> SetupFacts
```

  `serving` is `survey_at(...)`'s, exactly as `factory status` gets it (F-8, R-6); `hosts` follow from `serving.skipped` and the registrations' roots.
- **Rows, pure:** `pub fn setup_checks(config: &FactoryConfig, facts: Option<&SetupFacts>) -> Vec<SetupCheck>`, with `SetupCheck { name: String, state: CheckState, reason: String }`: `None` (not set up) gives `key` and each `definitions:<name>` `skipped`; `Some` gives K-3's row and one K-4 row per `[[repository]]`. `key: Err(())` or `serving: Err(())` gives the "records could not be read" rows, `key`'s included (its hosts come from the survey). Every reason is plain words from a fixed table, one sentence per `SkipReason`, `PauseReason`, `HostState` and `KeyReadiness`, naming agents and repositories by their `factory.toml` names and never a path.
- **`pub fn setup_ready(rows: &[SetupCheck]) -> bool`**: true when every row is `skipped` (not set up), or when `key` is `ok` and some `definitions:<name>` is `ok`.
- **Set up** (K-5): `<factory>/data/manyhands.sqlite3` and `<factory>/store.sqlite3` are both files (R-5).

## Part E: The CLI (K-3 to K-6)

- `CheckEnvironment` gains `setup: &dyn Fn(&FactoryConfig, &Path) -> Option<SetupFacts>`. The binary's own: when K-5's two files exist, `RepositoryService::open_at(<factory>/data)`, `FactoryStore::open_existing`, `runnable_set` as `factory status` computes it, then `gather_setup_facts` at the clock's now; otherwise `None`, having created nothing. A failure to open either gives facts whose `key` and `serving` are `Err(())`. It never opens `service.data_directory()`.
- `answer_check` appends `setup_checks(config, facts)` after the harness rows; `check_data(report, harnesses, setup)` sets `ready: report.ready && a_harness_is_usable(harnesses) && setup_ready(setup)`. Human output is unchanged in form.
- `schemas/v1/factory_check.schema.json`: its descriptions name the `tun` probe, `key`, `definitions:<name>`, the widened `skipped` and `missing`, and the new `ready`; no shape change. `factory run`'s start check is untouched (F-3): it never sees `SetupCheck`s.

## Part F: This Project's Definitions (K-7)

`.manyhands/factory/workflow.toml`:

```toml
# This project's factory workflow (PRD MH-WORKFLOW-003). The dispatcher reads
# it from the published primary; the manyhands-factory skill explains each key.
statuses = [
  "open",
  "implementing",
  "waiting",
  "review_ready",
  "changes_requested",
  "review_passed",
  "merge_approved",
  "merge_ready",
]
approval = "merge_approved"
reserved_statuses = []
reserved_fields = ["priority"]

[[queue]]
name = "implementation"
owner = "Vince Hodges <vince@imbas.ca>"

[actions]
waiting = "notify"
review_passed = "notify"
merge_ready = "close"
```

`.manyhands/factory/agents/implementer.md`:

```markdown
---
harness: claude
model: sonnet
may_set: [implementing, waiting, review_ready]
take:
  - queue: [implementation]
    status: [open, implementing, changes_requested]
    readiness: ready
  - queue: [implementation]
    status: [waiting]
    readiness: ready
    person_commented_since: true
---
You are the implementer in this project's factory: agent {agent}, worker {worker}.

Work on ticket {slug} ({ticket}), "{title}", in the repository {repo}. Your working directory is the ticket's worktree, {worktree}.

Read AGENTS.md there, then follow .agents/skills/working-on-a-ticket/SKILL.md, section "Factory mode", as the implementer. End every comment you add with the line: — implementer, {agent}, {worker}
```

`.manyhands/factory/agents/reviewer.md`: as the implementer's, with `harness: opencode`, `model: openai/gpt-6.2-sol`, `may_set: [review_passed, changes_requested]`, one `take` alternative `queue: [implementation]`, `status: [review_ready]`, `readiness: ready`, and a body that says "You are the reviewer", "Review ticket …" and "as the reviewer", signed "— reviewer, {agent}, {worker}".

`.manyhands/factory/agents/closer.md`: as the implementer's, with `harness: claude`, `model: sonnet`, `may_set: [merge_ready, changes_requested]`, one `take` alternative `queue: [implementation]`, `status: [merge_approved]`, `readiness: ready`, and a body that says "You are the closer", "Close ticket …" and "as the closer", signed "— closer, {agent}, {worker}".

The three bodies are written out in full in the files; only the words named above differ.

## Part G: Factory Mode (K-8)

A section "Factory mode" of `.agents/skills/working-on-a-ticket/SKILL.md`; "Choose the operating mode" names it as a third mode. Its rules, each grounded in the fact named or marked as this project's rule:

- G-0. **Only this section applies.** In factory mode the skill's numbered steps 1 to 7, loop mode, "Never" and "Last line of every run" do not: no fetch from `origin`, no push, no PR, no `gh`, no reviewer dispatched by the implementer, no last line. AGENTS.md's "Factory workers" section is the one place that says what else changes (R-17).
- G-1. **When.** The prompt says "Factory mode" and names the role. The worker runs in a sandbox with its own clone and data directory, no remote, no key and no `gh`; the internet is reachable (F-13).
- G-2. **Where.** The working directory is the ticket's worktree, `<clone>/.manyhands/worktrees/<ticket ULID>`. Pass the clone, the part of the worktree's path before `/.manyhands/worktrees/`, as `--repo` to every `manyhands-cli` command that takes it; quote paths, which may hold spaces. The clone has `main` and the ticket's branch, and the branch already holds the primary the dispatcher gave it (F-13).
- G-3. **Read** with `ticket show` and `comment list` (`manyhands-finding-work`, `manyhands-comments`), `git log` and `git diff main...HEAD` in the worktree.
- G-4. **Write the ticket only with the CLI:** `ticket save` for the status, and nothing else of the ticket (its title and body are the person's: this project's rule, since the guard does not protect them); `comment add` for every note, with a `comment_id` minted by `manyhands-cli id new` just before (the guard wants it minted during the run) and without `created_by`. Never edit a file under `.manyhands/` by hand (F-14).
- G-5. **Do the work as commits** on the ticket's branch in the worktree, under the clone's own identity. Edit an existing document's body under `docs/` as a file (RFC decision 17); never write Manyhands' front matter, never make a managed document and never use a `document` verb.
- G-6. **Never**, because the guard refuses the whole run or the run is lost (F-14): push, fetch, pull or add a remote; call `gh`; run `item sync`, `repo sync`, `poll once` or `ticket close` (they answer `publication_off`); make, delete or move a branch other than through `ticket create`, which includes every `document` verb; commit to `main`; amend, rebase or reset a commit already on the branch; change `queue`, `priority`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id` or `slug`; set a status the role may not; change another ticket, an existing comment, `.manyhands/factory/` or anything else under `.manyhands/`; change `.gitattributes`, `.gitmodules` or the CI files; run `git gc` or `git maintenance`, add a configuration include, or leave a link or FIFO in `.git`. And never `ticket create`: the guard would accept a new ticket's branch, so this is this project's rule (R-13, the skill's §4).
- G-7. **Statuses:** only those of the role (K-7). `merge_approved` is a person's.
- G-8. **Before stopping, commit everything.** Work not committed is lost; the next run starts from a new clone, the status and the comments (F-14).
- G-9. **The result** is the ticket's status and its comments. A run adds at least one comment, and its last comment says what was done, the evidence, and what is next. The dispatcher reads those, not the run's last line (`MH-FACTORY-002`).
- G-10. **Sign** every comment with the last line the prompt gives: `— <role>, <agent>, <worker>` (Cycle 06's decision 5).
- G-11. **Checks:** Cargo through Devenv, and the role's checks as AGENTS.md's "Factory workers" section gives them (decision 5); the section names them and does not restate them.
- G-12. **Implementer.** `open` or `changes_requested`: set `implementing`, then a start comment (the plan as steps and the test that proves each acceptance item; for `changes_requested`, how each note is addressed). `implementing`: resume after the last comment. Taken at `waiting`: read the person's answer, set `implementing`, go on. A ticket that needs a choice between behaviours, a contract change or a new mechanism, or the owner's input: a comment that asks, and `waiting`. Test first; commit as you go. When done: the implementer's checks, a comment with their commands and results, `review_ready`. If the checks would outlast the run (AGENTS.md's SSH targets alone take about 1 h 36 min here), commit, say so in a comment and stay `implementing`; the next run continues.
- G-13. **Reviewer.** Read the ticket, its comments, `git diff main...HEAD` and the implementer's evidence; check the change against the ticket's acceptance and AGENTS.md; run the reviewer's checks. Change no file. One comment: what you checked, which tests you ran and their results, the findings by severity. Then `review_passed` when nothing blocks, else `changes_requested`.
- G-14. **Closer.** The ticket is `merge_approved`, a person's approval of the branch as it stood. If `git merge-base --is-ancestor main HEAD` fails, `git merge main` with nothing else in the commit; on a conflict, `git merge --abort`, a comment and `changes_requested`. Then `git merge-tree --write-tree HEAD main` must be clean and the closer's checks must pass. Change nothing else: any other change voids the approval (`MH-WORKFLOW-002`). Pass: a comment with the evidence and `merge_ready`, which the dispatcher closes. Fail: a comment and `changes_requested`.

The skill's front matter and its normal and loop modes are unchanged, except that "Choose the operating mode" names three modes.

## Part H: The `manyhands-factory` Skill (K-9)

`skills/manyhands-factory/SKILL.md`, copied unchanged to `.agents/skills/manyhands-factory/SKILL.md` (R-15), with a `description` that begins "Use when", the overview link line the other skills have, and these sections:

1. **What the factory is**: definitions in the repository, local settings and data in the factory directory, workers in sandboxes, the dispatcher that checks, publishes and closes after a person's approval; a build with the factory (Wave 07) is needed, as the other skills say of their builds.
2. **Definitions**: `workflow.toml`'s keys and `agents/<name>.md`'s front matter, conditions and placeholders; read with `agent list`, `agent show`, `agent check`, `queue list`, `queue show`; write with `agent add`, `agent save`, `queue add`, `queue save` (one JSON example each, against its schema, with its `--input` command); a write commits to the primary and publishes nothing (`repo sync` does); `queue add` answers `path_not_found` until `workflow.toml` exists; and a write on the machine that holds a factory directory approves what it wrote when the file it replaced was absent or the approved version, which is why the writes show and wait.
3. **Approval**: `factory approve` lists what waits, with diffs; `factory approve --digest` is the person's.
4. **This project's workflow, as an example to copy**: K-7's tables and the four files' paths, written as code, not links (a link outside the skills fails `skill_links_stay_inside_the_set_and_resolve`).
5. **Local settings**: `factory.toml`'s keys, by name and purpose, `tun` and `nix_daemon` with their costs.
6. **Operating the factory**: `setup`, `login`, `check`, `run` and its modes, `stop`, `status`, `follow`, `clear`, each with who runs it (decision 11).
7. **A person's part**: putting a ticket in a queue, answering a `waiting` ticket, approving with `merge_approved`, each saved and published from the person's own clone (`ticket save`, `comment add`, `item sync`).
8. **Rules**: never run Git, or anything, in a worker's folder or the factory's clones; never register the factory's clones in one's own data directory; the factory runs on Linux only.
9. **Codes you will meet**: `platform_unsupported`, `factory_running`, `sandbox_unavailable`, `pull_request_mode`, `invalid_configuration`, `invalid_path`, `path_not_found`, `host_approval_required`, `host_replacement_required`, `unlock_required` and `already_applied`, each with what to do.

Also, edited in each tree on its own, since the trees differ (F-16): a row in the overview's "Which skill next" table ("Running agents on tickets: the factory, its definitions and commands"); the operating verbs in `references/autonomy.md`'s table row by decision 11, with phrases that appear in one column only. In `skills/` only: the README's row and "twelve" for "eleven". In `tests/cli/skills.rs` (E-9): `DESIGNED_SKILLS` gains `manyhands-factory`, and `AUTONOMY` gains `factory run`, `factory setup`, `factory login`, `factory stop` and `factory clear` with their columns.

## Part I: AGENTS.md (K-10)

A section after "Working on a ticket":

```markdown
## Factory workers

This project's factory runs agents on tickets in its queue (`.manyhands/factory/`, the `manyhands-factory` skill). Each runs in a sandbox with its own clone and data directory and no remote or key. When your prompt says "Factory mode":

- Follow the working-on-a-ticket skill's factory mode. "Dogfooding Workflow" and "Working on a ticket" above do not apply: there is no registered main checkout, nothing is fetched or published, and the dispatcher closes the ticket. Pass your clone as `--repo`.
- Cargo still runs through Devenv: the factory gives workers the Nix daemon (`nix_daemon = true`) and `/dev/net/tun` (`tun = true`), which the fast tier's sandbox tests need.
- The checks of each role (owner decision, 2026-12-12): the implementer, at review_ready, runs the static gates across the whole tree, the tests relevant to its change and the SSH targets the Development table selects by path; the reviewer reads the diff and the implementer's evidence and reruns by exact name only what it doubts; the closer runs the static gates and `git merge-tree`, and the relevant tests again only if main brought code since the review. The full suite and native CI run after merge.
- Never dispatch native CI or push.
```

`AGENTS.md:27` becomes: "Sessions inside the box of `scripts/ticket-loop` get `/dev/net/tun` from it, and factory workers from `tun = true`, so the sandbox tests can run there too."

## Part J: Worker Clones (K-12)

`prepare_worker`, after the identity, sets in the clone's local configuration `gc.auto = 0` and `maintenance.auto`, `gc.writeCommitGraph` and `fetch.writeCommitGraph` false, the four of `factory setup` (F-19). None is a configuration include, so the pack's scan of `.git/config` accepts them.

## Testing

Library tests first; real-sandbox rows where the behaviour is the sandbox's; no SSH case (the change adds no transport behaviour that needs SSH: the agent query is local, and nothing connects).

| Test | Layer | Pins |
| --- | --- | --- |
| `factory::config_tests::the_settings_parse` (E-1) | unit | `tun` false by default and in the template's parse |
| `factory::config_tests::harnesses_and_sandbox_paths` (E-1) | unit table | `tun = true`, `tun = false`, `tun = "yes"` (`wrong_type`) |
| `factory::sandbox_tests::the_arguments` (E-2) | unit | with `tun`: `Harness` binds `--dev-bind-try /dev/net/tun /dev/net/tun` first in its arm, after `--dev /dev`; `Prepare`, `Pack` and `Login` do not; without `tun`, every row as before |
| `factory::host_tests::a_nested_sandbox_needs_tun` | real, test first, design checkpoint | a harness run through `host_tests.rs`'s `scripted` (`/bin/sh -c`, `:226-235`), given the absolute paths of the host's `pasta` and `bwrap` (as the kit finds them) and of `true` (found on `PATH`), runs `pasta --config-net -- bwrap --unshare-user --unshare-pid --ro-bind / / --proc /proc --dev /dev <true>` and writes its exit status and the start of its error output to its worktree: without `tun` it fails and its error output names `/dev/net/tun`; with `tun` it is 0 (U-1). Off Devenv (native CI), a `tun` row that fails without naming the device skips with its reason (R-20) |
| `factory::stage_tests::the_probe_sees_the_host` (E-3) | unit | the twelfth probe and its target |
| `factory::check_tests::{the_sandbox_hides_the_host, a_check_is_skipped_when_one_it_needs_did_not_pass}` (E-4) | real and unit | `NAMES` with `tun`; the probe `ok` with `tun` off |
| `factory::check_tests::the_tun_probe` | real | the probe stage in a scratch sandbox built with `tun` off and targets `tun: Some(true)` finds "the tun device cannot be opened", and in one built with `tun` and targets `tun: Some(false)` finds "the tun device is there" (as `a_weakened_sandbox_shows_its_hazards` builds them); the full check with `tun` on: `tun` `ok` |
| binary `the_production_sandbox_check_names_only_the_check_that_failed` (E-11) and `check_is_given_the_sandbox_paths_the_configuration_names` (E-12) | unit table | `tun` true and false reach the start closure's `CheckInput`, the returned `SandboxSettings` and `factory check`'s `CheckInput` |
| `repository::keys::registry::tests::the_selected_key_readiness` (a new test in `registry_tests.rs`) | unit table | none selected; a key file removed after its registration (`Unreadable`); a key registered while missing whose file now exists (read as it is now); an unencrypted key; an encrypted key with no agent (`with_agent_socket_for_testing(None)`); on Unix, a `FakeAgent` that lacks it and one that holds it; off Unix, an encrypted key is `NeedsPassphrase` |
| `repository::read::credentials::tests::the_publication_authorities` (a new `credentials_tests.rs`, attached as `mod tests` the way `status.rs` attaches `status_tests.rs`) | unit table | an scp-form URL (port 22), an `ssh://` URL with a port, a `pushurl` on another host (two), no publication remote and a URL that is not SSH (errors) |
| `factory::check_tests::the_setup_checks` | unit table | every row of K-3 and K-4's tables, each `SkipReason`, `PauseReason`, `HostState` and `KeyReadiness` sentence, an agent `factory.toml` names that the set does not define, the facts unreadable, no reason holding a path, and `setup_ready` |
| `factory::check_tests::the_setup_facts_are_gathered` | unit | a factory's `data` registry and store in temporary directories (the patterns of `setup_tests.rs` and `status_tests.rs`), a registered local clone whose publication remote is an SSH URL (nothing connects), one host pinned and one not, no agent socket: the facts' key, hosts and serving |
| `factory::project_tests::this_projects_definitions` | unit | the committed `.manyhands/factory/` files, read through `read_definition_tree` from a tree built in a temporary repository: a valid set, three valid agents, K-7's tables, every `take` queue a queue of the workflow and every status one of its statuses, and the skill holding the "Factory mode" section the prompts name |
| `factory::worker_tests::the_clone_is_local_only_and_commits_as_the_worker` (E-13) | unit | after `prepare_worker`, the clone's local configuration also holds the four settings of Part J |
| binary `check_answers_before_it_runs_and_reports_what_the_checks_found` (E-5) | unit | the `key` row `skipped` before setup; nothing created |
| binary `check_is_ready_when_the_sandbox_and_one_harness_pass` (E-6) | unit | the count with `key`; `ready` before setup as before |
| binary `check_reports_the_setup_checks_once_set_up` | unit | injected facts: the rows after the harness rows, `ready` with and without `key` `ok` and a served repository |
| binary `the_setup_rows_read_the_factory_s_own_data` | unit | the binary's own `setup` closure over temporary directories: neither file, one of the two (`None`, nothing created), both (facts read from `<factory>/data`, the operator's data directory untouched); its factory selects no key or an unencrypted one, so the closure, which opens its service from the environment, never asks an agent (Part C asks only about a key that may have a passphrase) |
| `tests/cli/factory.rs::{factory_check_without_the_tools, factory_worker_probe_reports_as_its_last_line}` (E-8) | CLI | 26 rows: `tun` among the probes and `key` last, `skipped`; the twelve probe names; the golden |
| `tests/cli/skills.rs` (E-9) | CLI | the twelve skills, the README, every command catalogued, every JSON example, the links, and the autonomy columns of every verb in `AUTONOMY` |

## Named Edits To Pre-Existing Tests

- E-1. `factory::config_tests::{the_settings_parse, harnesses_and_sandbox_paths}`: the `FactoryConfig` literals (`config_tests.rs:81`, `:109`) gain `tun: false`; `harnesses_and_sandbox_paths` gains `tun` rows, and its `outcome()` formats `tun` beside `nix_daemon` (`:815-857`).
- E-2. `factory::sandbox_tests::{the_arguments, the_environment}`: their `SandboxSpec` literals gain `tun: false`; `the_arguments` gains the `tun` rows.
- E-3. `factory::stage_tests::the_probe_sees_the_host`: the `ProbeTargets` literal (`:1425`) gains `tun`, the order list gains `tun`, and the list of probes that do not run with no target gains it.
- E-4. `factory::check_tests::{the_sandbox_hides_the_host, a_check_is_skipped_when_one_it_needs_did_not_pass}`: `NAMES` gains `tun` (19); the `CheckInput` and `ScratchBuild` literals (`:102`, `:286`) gain `tun: false`.
- E-5. The binary's `check_answers_before_it_runs_and_reports_what_the_checks_found`: the exact data and lines gain the `key` row, `skipped`.
- E-6. The binary's `check_is_ready_when_the_sandbox_and_one_harness_pass`: `checks.len() == 2 + harnesses.len()`.
- E-7. The binary's `check_with` helper (`dispatcher_tests.rs:1048`): its `CheckEnvironment` literal gains a `setup` closure that answers `None`; the tests that use it compare fields, not the whole input.
- E-8. `tests/cli/factory.rs::{factory_check_without_the_tools, factory_worker_probe_reports_as_its_last_line}` and the golden `factory_check.json`: 26 names, `tun` at 18 after `nix_store` and `key` at 25 after the harness rows; states by index (with the test's empty `PATH`: `0..3` and `19..25` `missing`, every other row `skipped`, `key` included); the twelve probe names.
- E-9. `tests/cli/skills.rs`: `DESIGNED_SKILLS` gains `manyhands-factory`, `the_set_is_the_eleven_designed_skills` is renamed `the_set_is_the_designed_skills`, and `AUTONOMY` gains the five operating verbs of Part H.
- E-10. The literals of F-6 and F-7 outside the tests above (`host_tests.rs:331`, `:2774`, `end_to_end_tests.rs:1194`, `sandbox_support.rs:121`, `login_tests.rs:944`, the binary's `dispatcher_tests.rs:1587`): the new fields, each in the task that adds them.
- E-11. The binary's `the_production_sandbox_check_names_only_the_check_that_failed`: rows with `tun` true and false, its start closure recording `input.tun`, and the returned settings' `tun` checked.
- E-12. The binary's `check_is_given_the_sandbox_paths_the_configuration_names` (`dispatcher_tests.rs:1277`): a configuration with `tun = true`, and `input.tun` checked.
- E-13. `factory::worker_tests::the_clone_is_local_only_and_commits_as_the_worker` (`worker_tests.rs:196`): the clone's local configuration checked for the four settings of Part J.

## Document Amendments

- D-1. RFC "Workers" (the sandbox, and Cycle 07's amendment): with `tun = true` the harness's sandbox, and only it, binds the host's `/dev/net/tun` after its private `/dev` (decision 3, K-1), with the cost; the start-check sentence of Cycle 07's amendment ("from `sandbox` through `nix_store`", RFC line 334) now runs through `tun`; worker clones' four Git settings (K-12). Dated, by Cycle 08.
- D-2. RFC "The factory directory" (`factory.toml`'s keys, where `nix_daemon` is described): `tun`, a boolean, false when absent, `wrong_type` otherwise.
- D-3. RFC "Safety rails, notices and operating commands" (`factory check`, and Cycles 07's and 07b's amendments, RFC lines 393 and 395): the `tun` probe and the start check; `key` and `definitions:<name>`, before and after setup, local only; the widened `skipped` and `missing`; `ready`; that after setup the check opens the factory's data and store as `factory status` does (decision 9). The sentence that the definition and key checks wait for Cycle 08 is superseded.
- D-4. CLI contract: the `factory check` row and Cycle 07b's amendment of it (the twelve probes, the two new kinds of row, the widened states, `ready`, before and after setup, the golden's 26 rows), and `factory run`'s start-check sentence with `sandbox_unavailable` (`cli-contract.md:1126`).
- D-5. RFC "Skills and documents": factory mode added beside loop mode until Cycle 08b removes loop mode and the script; the `manyhands-factory` skill delivered; "Suggested Cycles" and "Required evidence": Cycle 8 split, the evidence Cycle 08b's.
- D-6. The Wave 07 document (a managed document, `01M91C19HE0264MV1QH1CP7ZJ7`): at approval, Cycle 08's section to this Cycle's scope, a Cycle 08b section, and the Theme's and the dependency sentence's counts; at the close, Cycle 08's boxes. Each saved and promoted with the owner.

## Rulings

- R-1. **`--dev-bind-try`, in the `Harness` arm only.** Every harness sandbox runs under pasta, which needs the host's device itself (F-6), so a harness sandbox never starts without it; `-try` only keeps a missing device from becoming bubblewrap's own error. Cost if wrong: none.
- R-2. **The `tun` probe always runs** and checks absence when `tun` is off, as `nix_store` checks the daemon's socket. Cost: one more probe line for every machine.
- R-3. **The `tun` probe is in `factory run`'s start check**, as every probe is. Cost: a factory with `tun = true` whose sandbox cannot open the device does not start, which is the point.
- R-4. **The key and definition checks are `SetupCheck` rows outside `CheckReport`**, so the start check never sees them (F-3), as Cycle 07b kept its harness rows outside. Cost: a third list in `check_data`.
- R-5. **"Set up" is the registry and the store both existing**, and the check opens them as `factory status` does (decision 9). Cost: Known Limit.
- R-6. **The definitions rows reuse `survey_at`**, so `factory check` says what the dispatcher and `factory status` would. Cost: the survey also lists tickets, which the rows do not use.
- R-7. **`selected_key_readiness` in `keys/`, `agent_holds` in `transport/agent.rs`.** No public read says whether the agent holds a key (F-10); the query is local. Cost: the change reaches `src/repository/keys/` and `src/repository/transport/`, so AGENTS.md's table runs every SSH-harness target at the gate (about 1 h 36 min).
- R-8. **`publication_authorities` in `read/credentials.rs`**, both fetch and push endpoints, since the dispatcher fetches and pushes. Cost: none.
- R-9. **The definitions are committed on this ticket's branch** and land with its close (departure 2; F-20). Cost: they wait for `factory approve --digest` in Cycle 08b, which a definition write would have spared.
- R-10. **The closer runs on Sonnet** (decision 4 allowed Haiku or Sonnet): its checks need judgement about what the primary brought and when to hand back. Cost: a dearer closer; `agent save` with `model: haiku` changes it.
- R-11. **One queue, `implementation`, owned by the owner; `priority` reserved; no reserved status beyond the approval; no `serves`.** The RFC's example, with the owner's identity, which receives a ticket's notices when it has no assignee. Cost: none; Cycle 08b adds `serves` for the hub if this repository is it.
- R-12. **The prompts name AGENTS.md and the skill file by path**, so every harness reads them, whether or not it loads project skills or AGENTS.md itself (U-4). Cost: a renamed skill breaks the prompts, which the project test catches (A7); a hub's second repository has no such file, Cycle 08b's obligation 3.
- R-13. **Factory mode files no tickets and uses no `document` verb.** A document's branch is refused (F-14), and the skill's §4 already says not to file tickets for out-of-scope work (F-17); the guard would allow a new ticket's branch, so this is this project's choice. Follow-up work goes in the comment. Cost: a person files follow-ups; Cycle 08b revisits.
- R-14. **The signature line is `— <role>, <agent>, <worker>`**, the prompt's last instruction. Cost: none.
- R-15. **`manyhands-factory` goes into both trees with the same text**; the overview, which already differs between the trees (F-16), and `autonomy.md` are edited in each tree on its own. Cost: copies to keep in step.
- R-16. **The operating verbs' autonomy** is decision 11, pinned by `AUTONOMY` (E-9).
- R-17. **AGENTS.md's worker section is the one place** that says what changes for a worker and what each role checks; factory mode names it and does not restate it (G-0, G-11), and the `manyhands-factory` skill names AGENTS.md as code, not as a link. Cost: none.
- R-18. **No new integration target and no SSH case.** Cost: none.
- R-19. **No `changed_since` condition and no agent named in another's filter**, so an OpenCode implementer is one more file with the implementer's `take` (decision 4). Cost: none.
- R-20. **The nested-sandbox test skips off Devenv** when the outer sandbox starts and the nested ones cannot for another reason than the device (a host's own policy, such as Ubuntu's restriction of unprivileged user namespaces): it reads `MANYHANDS_REQUIRE_SANDBOX` itself, as `sandbox_support` does, and skips with its reason only when that is not `1` and the `tun` row's error output does not name `/dev/net/tun`; under Devenv it fails. Cost: native CI may not show it.
- R-21. **The key's file is judged now**, by `private_key_source_state`, not by the state stored at its registration (F-10). Cost: one `metadata` call; a file that is there and cannot be opened reads as a passphrase key (a Known Limit).
- R-22. **A host that cannot be told is `failed`** (`HostState::Unknown`), so a repository with no publication remote or a URL that is not SSH never passes `key` silently. Cost: none.
- R-23. **Visibility**: `KeyReadiness` is re-exported from `keys/mod.rs`, and `SetupFacts`, `HostState`, `SetupCheck`, `setup_checks`, `setup_ready` and `gather_setup_facts` from `src/factory/mod.rs`, so the binary uses them and no `expect(dead_code)` is needed on a reachable item. Cost: none.

## Unverified

- U-1. **Nested pasta, and bubblewrap inside it, start in a harness sandbox that has `/dev/net/tun`.** By reading: bubblewrap blocks nested user namespaces only with `--disable-userns`, which is not used; the seccomp program refuses only the keyring calls, x32 and other architectures; a new user namespace has a full capability set inside it. Not settled by reading: a nested `/proc` mount and pasta's namespace set-up under locked mounts, and a host's own policy. Task 1's test settles it first; if the `tun` row fails, the Cycle stops for the owner, since decision 3 rests on it.
- U-2. **Devenv in a worker with the Nix daemon.** It cannot run here (the planning account is trusted, so `nix_daemon = true` refuses); Cycle 08b's first run settles it.
- U-3. **`claude --model sonnet` and `opencode run -m openai/gpt-6.2-sol` under the factory's logins.** The names are Claude Code's alias and the entry `opencode models` listed for the owner's login on 2026-12-12; Cycle 08b's first runs settle them.
- U-4. **Each harness reads the files the prompt names.** Both read files in the working directory; whether either also loads `.claude/skills` or AGENTS.md on its own does not matter (R-12). Cycle 08b's first runs settle it.
- U-5. **A worker name with a space** puts a space in the clone's, `CARGO_HOME`'s and `CARGO_TARGET_DIR`'s paths, which some build scripts mishandle; Cycle 08b's roster avoids it.

## Alternatives Rejected

- **The definitions through `agent add` and `queue add` after the close**: `queue add` cannot create `workflow.toml` (departure 2).
- **`--dev-bind` without `-try`**: no gain, since the outer pasta already needs the device (R-1).
- **A `tun` check in `LEADING`**: it would test the host, not what the sandbox gets.
- **The key check by connecting to each host**: the network and the key at check time (decision 6).
- **A second type of row for the definitions**: `SetupCheck` serves both (R-4).
- **Factory mode as a skill of its own**: the RFC puts it in the working-on-a-ticket skill.
- **A binary test that builds its own failed report to show the start check refuses on `tun`**: it cannot fail, since the start check refuses on any failed row by name (F-3); E-11 pins the setting's path instead.

## Risks

- **The fast tier inside a worker** may still fail for a reason the planning machine cannot show (Devenv in the sandbox, U-2; tests that probe the host from inside the harness's namespace). Cycle 08b's first run shows it, with this Cycle's documents to amend.
- **A worker's memory**: a build in a worker shares the dispatcher's cgroup (vh-bd835); Cycle 08b runs one implementer at first.
- **Skill drift** between `skills/` and `.agents/skills/` (R-15).

## Amendments In Execution

None yet.
