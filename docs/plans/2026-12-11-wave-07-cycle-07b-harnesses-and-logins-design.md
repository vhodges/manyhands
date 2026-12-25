---
id: 01M9JY3F2ZCGX00VFHNJ9HHV68
title: 'Wave 07 Cycle 07b Design: Harnesses, Harness Homes And Logins'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07b Design: Harnesses, Harness Homes And Logins

Ticket: vh-d0s9y (`01M9EE16APYM6HHEE4M2N6DSK2`). Cycle document: [Cycle 07b](../Cycles/wave-07-cycle-07b-harnesses-and-logins.md). Plan: [Cycle 07b implementation plan](2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md).

Status: **approved**, 2026-12-11 (decision 17): revision 4 (Cycle document `10939956`, design `fd4f4bd5`, plan `c49303b7`), with the approval's edits in revision 5. Revisions 1 to 3 had independent reviews; revisions 4 and 5 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 4 and 6 and the final review (decision 19). Implementation: authorized, 2026-12-11 (decision 20). Named edits E-1 to E-12 are approved, and in advance any edit that only adds this Cycle's names, fields or rows to what a test pins (decision 18); any other edit to an existing test stops for the owner. Implemented 2026-12-11 and review-ready at `cda6e8d5`; what execution changed is in "Amendments In Execution" below.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-12 is built on Cycle 07's sandbox and host. It changes no Cycle 07 outcome table row (Cycle 07's K-7, K-8) except as the named edits say, adds no result code, and adds two `factory.toml` problem codes. A finding that would change the contract, a decision or acceptance goes to the owner.

## Conventions

- File and line references are to the branch at `99e58670` (main `6a8734a8`).
- "The home" is a run's `workers/<worker>/home`; "the operator's home" is the dispatcher's `HOME`.
- "Real" marks a test that starts real sandboxes through `sandbox_support::SandboxKit` and fails, not skips, under Devenv (Cycle 07's AGENTS.md sentence).
- Ruling numbers R-n are this design's; Cycle 07's rulings are named "Cycle 07's R-n".

## Baseline Facts

F-1. `HarnessSpec { name, command, model_args }` (`src/factory/config.rs:162-173`); `expand(prompt, worktree, model)` fills `{prompt}` and `{worktree}` in one pass and puts `model_args` with `{model}` right after the program (`config.rs:181-199`).

F-2. The reader allows only `command` and `model_args` in a `[harness.<name>]` table; any other key is `unknown_key`, a missing `command` is `missing_key` (`Reader::harness`, `config.rs:1037-1069`); arguments are checked by `Reader::arguments` and `valid_argument` (`config.rs:1072-1110`, `229`). No harness name is reserved.

F-3. `runnable_harnesses(config, allowed, path)` iterates `config.harnesses` only (`config.rs:427-443`); its callers are the CLI's `runnable_set` (`src/bin/manyhands-cli/dispatcher.rs:560-572`), `config_tests.rs:1412, 1420, 1438` and `pause_tests.rs:887`. `factory run` computes it once, when it starts (`dispatcher.rs:771`); `factory status` at each call (`dispatcher.rs:1629-1639`).

F-4. The host's harnesses are `config.harnesses` by name (`src/bin/manyhands-cli/dispatcher.rs:651-655`, in `sandbox_settings`, `599-669`); `Config::spawn_stage` looks the run's harness up and expands it (`src/factory/host.rs:722-741`).

F-5. `Shape { Prepare, Harness, Pack }` (`src/factory/sandbox.rs:196-204`). Mounts are written per shape in `bwrap_arguments` (`sandbox.rs:587-…`, step 4 at `646-670`); every shape binds the worker program under `/run/manyhands/bin` after `--tmpfs /run` (`631-637`). The harness's command runs directly inside bubblewrap (`inner_command`, `sandbox.rs:460-476`); `prepare` and `pack` run `PROGRAM_IN_SANDBOX <stage>`. The sandbox's environment is `--clearenv` then one `--setenv` per variable on bubblewrap's command line (`sandbox.rs:615-617`), from `sandbox_environment` (`sandbox.rs:531-563`), whose passed, set and absent names are `PASSED_VARIABLES` (`120`), `SET_VARIABLES` (`154`) and `ABSENT_VARIABLES` (`139`). `Shape::Harness` is special-cased in `command`'s pasta wrapper (`416`, `428-452`), `--unshare-net` (`608`) and step 4.

F-6. `prepare_work` empties the home inside the `prepare` sandbox (`src/factory/worker.rs:466-492`), called from `prepare_worker` (`worker.rs:227`), which the `prepare` stage runs (`src/factory/stage.rs:410`).

F-7. `RunRequest` (`worker.rs:52-73`) derives only `Clone, Debug`. The request file is `stage.rs`'s `WorkerRequest` (`stage.rs:268-283`), written by `write_worker_request` (`297-338`) and read back in `read_request` (`372-406`). `RunRequest` is built at `run.rs:1580`, `run/after.rs:57`, `host.rs:1443`, `stage.rs:379` and `worker_tests.rs:151`.

F-8. The internal stages are `launch`, `prepare`, `pack` and `probe` (`stage.rs:250-253`). `launch` accepts the stages `prepare`, `harness` and `pack` (`stage.rs:541-546`), takes prohibited addresses only for `harness` (`560`, `569-571`), and hands bubblewrap its seccomp program through a pipe whose descriptor replaces `--seccomp`'s value (`stage.rs:580-610`).

F-9. Two pumps per stage copy its standard output and error through `Filter` (escape sequences and controls removed, on bytes) into the log (`host.rs:297-303`, `394-407`, `831-839`); `Log::write` stops at the 64 MiB cut (`host.rs:227-250`); a stage's pumps are joined before `poll_stage` gives its status (`host.rs:583-589`). `RunState::advance` takes the harness's status from `harness_status`, which gives pasta's status also for a harness the host ended (`host.rs:894-911`), and starts `pack`; `pack`'s `Packed::Done` ends the run `RunEnd::Exited(code)`, `Packed::Fault` with an empty pack too (`host.rs:988-1018`).

F-10. `RunEnd::RateLimited` exists (`worker.rs:176-187`) and only the test host produces it (`worker.rs:675, 698`); the dispatcher consumes it (`src/factory/run/after.rs:99`), lets it win over the dispatcher's own ending (`src/factory/rails.rs:92-98`) and never counts it (`records.rs:2644-2671`).

F-11. `check()` runs `LEADING` then `PROBES`, 18 names (`src/factory/check.rs:38`, `stage.rs:44`); `CheckReport::first_problem` (`check.rs:117-123`) is `factory run`'s start check (`sandbox_settings`). `CheckDto.name` is `&'static str` (`dispatcher.rs:2027-2031`); `check_text` pads names to 14 columns (`dispatcher.rs:2052`); `CheckEnvironment` injects only `nix` and `run` (`dispatcher.rs:2004-2016`). `ScratchWorker::harness_command` runs the `probe` stage only (`host.rs:1531-1569`).

F-12. The `keys` probe requires `<factory>/logins` to be invisible in the sandbox (`check.rs:794-809`); the `home` probe requires an empty `HOME` in the probe's scratch worker (`stage.rs:731-736`).

F-13. `CREDENTIAL_PATHS` holds 22 paths under the home, among them `.claude`, `.claude.json`, `.codex`, `.local/share/opencode`, `.config/opencode`, `.cache/opencode` and `.local/state/opencode` (`config.rs:281-304`); `SYSTEM_REFUSED` is `/proc /sys /dev /run /tmp` (`config.rs:277`); `refuse_with` judges `sandbox_paths` written and resolved (`config.rs:341-402`).

F-14. `Terminal::ask(prompt, echo)` returns a zeroizing answer or `None` when cancelled (`src/bin/manyhands-cli/terminal.rs:12-18`); the terminal's termios calls are in `terminal/unix.rs`. A verb gets a terminal only when `CommandSpec::prompts()` is true, that is for `Mutation` and `UnlockingRead` (`catalog.rs:60-62`), and under `--json` only for `factory setup` and `factory run` (`startup.rs:98-107`).

F-15. `factory status --watch` is `answer_watch` with `WatchEnvironment { out, sleep, interrupted }`, a one-second interval, ended by an interrupt (`src/bin/manyhands-cli/dispatcher.rs:1695-1806`).

F-16. The store's `runs` table holds `id`, `worker`, `began_at`, `ended_at` and `result` (`src/factory/store.rs:579-581`); `run_progress.kind` is `run`, `release` or `clear` (`store.rs:639-672`); `FactoryStore::open_existing` answers `Ok(None)` with no store (`store.rs:287-295`); `records::running` says whether a dispatcher runs (`records.rs:1006`); `ended_at` is written when the run's end is recorded (`records.rs:1155-1163`). A run's log is `logs/run-<id>.log`, opened append-only, mode 0600, without following links (`host.rs:211-225`, `1197-1203`).

F-17. 101 verbs are catalogued (`tests/cli/inventory.rs:523`), and `the_catalog_and_the_rfc_taxonomies_name_the_same_verbs` reads `docs/RFC/cli-contract.md`'s taxonomy (`inventory.rs:25`, `469-524`); the factory's verbs are `CommandSpec`s (`catalog.rs:1521-1585`). Goldens are asserted by `tests/support/cli.rs` (`CLI_CASES`), whose children run under `setsid` (`cli.rs:74-88`); every data root needs one (`tests/mutation_contract.rs`, `DATA_ROOTS`, 94). `tests/support/pty.rs` gives a CLI test a private controlling terminal.

F-18. `ConfigProblemCode::ALL` has 21 codes (`config.rs:548`), published in `factory_setup`, `factory_run` and `factory_status`'s schemas and pinned by `tests/read_contract.rs:868-892`.

F-19. `regex` 1.13.1 is in `Cargo.lock` through other crates and is not a direct dependency.

F-20. Codex writes `auth.json` through a temporary file in the target's folder and a rename; it follows a link at `$CODEX_HOME/auth.json` to its target and keeps the link; its cross-process lock is `$CODEX_HOME/auth.lock`, opened through any link (openai/codex `codex-rs/login/src/auth/storage.rs:177-222, 366-388`, `storage_file.rs:10-67`, read 2026-12-11). Its `exec --json` writes events `thread.started`, `turn.started`, `turn.completed`, `turn.failed`, `item.*` and `error` on standard output.

F-21. Claude Code reads `CLAUDE_CODE_OAUTH_TOKEN` before stored credentials; `claude setup-token` prints a one-year token and saves nothing; `claude -p` shows no trust dialog; with `--output-format stream-json` its last line is a `result` event carrying `is_error` (Claude Code's docs, read 2026-12-11).

F-22. OpenCode 2.2.1's `run` has no `--dir` and takes `--format json`; `--standalone` runs a private server; `opencode auth export [<target>]` prints the stored credentials as JSON; `opencode auth import [<file>]` reads them back; with `--format json` an error is a line `{"type":"error",…,"error":{…,"message":…}}` (`--help` on the planning machine; `packages/cli/src/run/run.ts`).

F-23. `process::spawn` gives every stage standard input `/dev/null`, piped output and a process group of its own (`src/factory/process.rs:150-157`); `start_captured`, `Stage`, `poll_stage`, `bwrap_process_one` and the ending code are private to `host.rs`. `setup.rs`'s `inspect` (`256`) and `make_private_directory` (`343`) are private. `spawn` sets the parent-death signal and a new session keyring in the child (`process.rs:139-180`). `track_process_one` skips only `Shape::Harness`, whose process 1 is a number of pasta's namespace (`host.rs:511-520`), and `RunState::end` ends a harness through `bwrap_process_one` (`host.rs:1049-1072`, `1129`).

F-24. `read_small_file` opens without following links or blocking and checks the descriptor (`stage.rs:350-365`), as `info_child` does (`host.rs:524-531`). `launch` finds an option of bubblewrap's by its first occurrence (`option_value_at`, `stage.rs:528-531`). The CLI holds its terminal only as `Box<dyn Terminal>`, whose Unix `Tty(File)` is private (`terminal.rs:12-20`, `terminal/unix.rs:10`). A second interrupt re-raises `SIGINT` with its default action (`interrupt/unix.rs:40-55`), and only `SIGINT` is handled. `path_with_fake_tools` gives a CLI unit test the three tools (`dispatcher_tests.rs:2746`). pasta closes every descriptor above 2 that it inherits, but the one `--fd` names (the passt binary's own messages), so nothing but the three standard streams and the file system reaches `launch` from the host. `LineEditor::feed` drops every byte below 0x20 (`terminal.rs:64`), escape included. The control folder `exchange/<worker>` is mounted in no sandbox (`host.rs:701`). `factory check`'s catalog summary names only the sandbox and the Nix daemon (`catalog.rs:1570`).

## Part A: Profiles And `factory.toml` (K-1 To K-3)

`HarnessSpec` (`config.rs`) grows:

```rust
pub struct HarnessSpec {
    pub name: String,
    pub command: Vec<String>,
    pub model_args: Vec<String>,
    /// How many arguments of `command` come before `model_args` (1: after the program).
    pub model_after: usize,
    /// Variables set for the harness alone; values may hold `{home}`.
    pub environment: Vec<(String, String)>,
    pub login: Option<Login>,
    /// Rust `regex` patterns, matched without regard to case.
    pub rate_limit_patterns: Vec<String>,
    /// Where they are matched: a built-in's error event, or `None` for raw lines.
    pub error_event: Option<ErrorEvent>,
    /// As written: absolute, or starting `~/`.
    pub home_sources: Vec<String>,
    /// Relative to the home.
    pub rewrite: Vec<PathBuf>,
    /// Relative to the home: where a built-in's `home_sources` must lie.
    pub own_folders: Vec<PathBuf>,
    /// Relative to the home: files no `home_sources` entry may be, hold or lie in.
    pub credential_files: Vec<PathBuf>,
    /// Relative to the worker's folder: caches `prepare` removes.
    pub cleared_caches: Vec<PathBuf>,
}

pub enum Login {
    /// The command shows a token the operator pastes; the run gets it as `variable`.
    Token { command: Vec<String>, variable: String },
    /// The command leaves `files` (relative to the login's home); each is kept; `links` are linked.
    Shared { command: Vec<String>, files: Vec<PathBuf>, links: Vec<PathBuf> },
    /// The command signs in; `export` prints the login; `import` (the file appended) takes it back.
    Imported { command: Vec<String>, export: Vec<String>, import: Vec<String> },
}

pub enum ErrorEvent { Claude, Codex, OpenCode }
```

A new module `src/factory/harness.rs` holds `built_in_harnesses() -> [HarnessSpec; 3]` with K-2's values, `ErrorEvent::message(line: &str) -> Option<String>` (the line parsed as a JSON object of K-2's shape, and its message), and `RateLimit` (a `regex::RegexSet` built case-insensitive from a harness's patterns, with its `ErrorEvent`). `expand` takes `model_after` into account (R-4); `HarnessSpec::environment_for(home: &Path) -> Vec<(OsString, OsString)>` fills `{home}`.

The reader (R-1): `Reader::harnesses` reads the tables as today; a table whose name is a built-in's starts from that built-in and each key it sets replaces the built-in's (a `command` it sets also resets `model_after` to 1; `rate_limit_patterns` it sets keep the built-in's `error_event`); `login` in such a table is `unknown_key` (R-3). `command` stays required for any other name. `FactoryConfig.harnesses` is the three built-ins, in K-2's order, adjusted, then the custom harnesses in the file's order; `FactoryConfig::without_file()` holds the three built-ins. New key checks:

| Key | Type | Check | Problem |
| --- | --- | --- | --- |
| `environment` | table of strings | names `[A-Z_][A-Z0-9_]*` and none of `PASSED_VARIABLES`, `SET_VARIABLES`, `ABSENT_VARIABLES`, `TERM`, the harness's login variable, nor ending `_TOKEN`, `_KEY`, `_SECRET` or `_PASSWORD` (R-16); values no control character, no brace but `{home}` | `invalid_variable` |
| `rate_limit_patterns` | array of strings | at most 32, each at most 1 KiB, each compiles | `invalid_pattern` |
| `home_sources` | array of strings | absolute, or starting `~/`; no `..` component | `invalid_sandbox_path` |
| `rewrite` | array of strings | relative, no `..` | `invalid_sandbox_path` |
| `login` (custom) | inline table `command`, `files` | `command` as `command` without placeholders; `files` at least one, relative, no `..`, no file name twice | `invalid_command`, `invalid_sandbox_path`, `empty_list` |

A wrong TOML type is `wrong_type` as everywhere. `ConfigProblemCode` gains `InvalidPattern` and `InvalidVariable` after `InvalidSandboxPath` (23 codes, R-15), and the three schemas' enumerations grow. `CONFIG_TEMPLATE` gains the keys, commented, so its uncommented copy still parses (`config_tests.rs:134-143`). A custom harness's `login` has `links` equal to its `files`.

## Part B: The Harness Home (K-4)

**Refusal.** `refuse_home_sources(harness, roots: &RefusedRoots) -> Result<Vec<HomeSource>, Vec<ConfigProblem>>` (`config.rs`, beside `refuse_sandbox_paths`), with K-4's rules: the written path (after `~/` is the operator's home) against the home, the harness's own folders (built-in) or `CREDENTIAL_PATHS` (custom), the factory and data directories, the login's paths, the harness's `credential_files` (is, holds or lies in, by path) and the other entries and link paths; the resolved path against `SYSTEM_REFUSED`, `NIX_DAEMON_DIRECTORY`, the factory and data directories, `CREDENTIAL_PATHS` other than the own folders (the lists `refuse_with` uses, F-13) and the harness's `credential_files`, so `~/.claude/skills` linking to `~/.claude` is refused. A missing entry is left out. `HomeSource { source: PathBuf /* resolved */, target: PathBuf /* relative to the home */ }`. A refusal is a problem at `harness.<name>.home_sources[<index>]` that makes the harness not runnable (R-9, Part F).

**The plan.** `RunRequest` gains `home: HomePlan`, and `WorkerRequest` (`stage.rs`) carries it as a serde field with `#[serde(default)]`, written by `write_worker_request` and read back by `read_request`; every place that builds a `RunRequest` (F-7) gives `HomePlan::default()` except the host:

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomePlan {
    pub operator_home: PathBuf,
    /// In mount order: the n-th is at `/run/manyhands/sources/<n>` in `prepare`.
    pub targets: Vec<PathBuf>,
    pub rewrite: Vec<PathBuf>,
    /// A shared login's links: each path in the home becomes a link to `/run/manyhands/login/<file name>`.
    pub links: Vec<PathBuf>,
    /// Relative to the worker's folder.
    pub cleared_caches: Vec<PathBuf>,
    /// An imported login's import command; the file is `/run/manyhands/login/auth.json`.
    pub import: Option<Vec<String>>,
    pub bounds: HomeBounds, // bytes 1 GiB, entries 200,000, rewrite 8 MiB, import 60 s
}
```

`SandboxSettings` gains `operator_home: PathBuf` and `home_sources: BTreeMap<String, Vec<HomeSource>>` (the allowed sources, by harness), which the CLI's `sandbox_settings` computes; `start_run` fills the plan from the run's harness, giving only the sources that exist then.

**The mounts.** `SandboxSpec` gains `sources: &[PathBuf]` and `login: Option<LoginMount>`. For `Prepare`, `bwrap_arguments` binds each source with `--ro-bind-try` at `/run/manyhands/sources/<n>` after the worker's folders (R-27), and an imported login's file read-only at `/run/manyhands/login/auth.json`.

**The fill.** `prepare_worker` calls `fill_home(&request.home, work, mounts)` after `prepare_work` (`worker.rs`), `mounts` being `/run/manyhands` in production and a temporary folder in unit tests: remove the cleared caches as they are, after `prepare_work` has made each cache folder a real folder, walking from `work` without following links; for each target whose mount exists, walk `/run/manyhands/sources/<n>` without following links and without a descriptor per level (as `prepare_work` walks), copying folders (mode `u+rwx`), regular files (mode kept, `u+rw` added) and links (their target text as it is) to `home/<target>`, making missing parents; other file types are passed over; past the bounds the step fails. Then each copied regular file `rewrite` names, within the bound, has every `<operator_home>/` replaced by `<home>/`, byte for byte; a `rewrite` path that is a link or was not copied is left alone. Then each `links` entry becomes a link to `/run/manyhands/login/<its file name>`, its parent made. Then, for an imported login, the import command with the file appended runs as a child with standard input `/dev/null`, its output to `prepare`'s, `XDG_CACHE_HOME` and `npm_config_cache` set to folders of the sandbox's `/tmp` (R-37), within the bound. A failure is `prepare`'s failure (`failed:prepare_failed`, never counted).

## Part C: The Login In A Run (K-5)

**Reading under `logins/`** (R-31). One helper, `read_login(path, bound)`, opens with `O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`, checks with `fstat` that the descriptor is a regular, non-empty file within `bound`, and reads it from that descriptor; the host, `factory check` and `factory login` read nothing under `logins/` any other way, and `keep` opens `auth.lock` the same way.

**Before a run.** `SandboxHost::start_run` reads the run's harness's kept login with `read_login` (`token` 16 KiB, `auth.json` and each shared `files` name 1 MiB); one that cannot be read, or, for Codex, is not a JSON object holding an object `tokens` or a string `OPENAI_API_KEY`, or, for OpenCode, not a JSON object, or a token not of K-7's form, ends the run `Err(HostFailure::HarnessFailed)`, as an unknown harness does, before anything starts (R-12). A token's file holds the token alone; one trailing line break, as an editor leaves, is dropped. What it read is kept, zeroizing, for the token's hand-over and the redaction.

**The token** (R-5, R-32, R-33). The Cycle document's token table is the contract; this is the starting mechanism, which Task 4's design checkpoint confirms or replaces. For a `Token` login, `command()` puts `--args <ARGS>` in bubblewrap's arguments right after `--clearenv`, before any `--setenv`, so `option_value_at` finds it whatever a variable's value holds; and gives `launch` `--secret <NAME> <FILE>` before the prohibited addresses, `<FILE>` being `exchange/<worker>/secret-harness`. Just before spawning the harness stage the host writes the token it read at the run's start to that file (created new, `O_EXCL | O_NOFOLLOW`, mode 0600); no sandbox mounts the control folder (F-24), and pasta passes no descriptor on, which ruled out a pipe. `launch` reads it with `read_small_file` (at most 16 KiB), removes it, checks K-7's form (20 to 4,096 letters, digits, `-`, `_` or `.`), writes `--setenv\0<NAME>\0<token>\0` into a second pipe, replaces `--args`' value with that pipe's descriptor as it does `--seccomp`'s, and passes it on; any failure is `launch`'s own (its marker, so `failed:harness_failed`). The host removes the file too once the stage has started or failed to, and `start_run` and `Drop` remove one an earlier run left, so the token is on disk in the control folder only between the spawn and `launch`'s read, as it is in `logins/claude/token` all along. bubblewrap reads the pipe at that point of its arguments, so the variable is set after `--clearenv`. The token is in no argument of any process and is not mounted. No stage of ours runs inside the harness's sandbox.

**The shared login.** For a `Shared` login, `Harness`'s step 4 binds `logins/<harness>` read-write at `/run/manyhands/login` after the worker's folders (R-2); the links are `prepare`'s (Part B). The `keys` probe's `<factory>/logins` stays invisible (F-12): nothing is bound at its own path.

**The imported login** runs in `prepare` (Part B); the harness's sandbox has nothing of it.

**Environment** (R-6). The profile's `environment_for(home)` is added after `sandbox_environment`'s variables for `Harness` alone, as `--setenv` pairs: they are not secrets (Part A's refusals).

**Redaction** (R-25). `start_run` takes the values from what it read, each at most 4 KiB: the token; for Codex, `OPENAI_API_KEY` and `tokens`' `id_token`, `access_token` and `refresh_token` when they are strings of at least 16 characters (at most 4); for an OpenCode export, every JSON string value of at least 16 characters (at most 64); for a custom shared login, every JSON string value of at least 16 characters of each file that parses (at most 8 in all, since workers can write those files). Each pump of each of the run's stages has its own `Redactor` state over those values and passes the filtered bytes through it before `Log::write`: every exact occurrence becomes `[login]`, holding back up to the longest value's length less one byte across reads and flushing at the end of the stream.

## Part D: Rate Limits (K-6)

`host.rs` gains `Tail`: the last 40 complete lines, each cut to its bound (64 KiB on standard output, 4 KiB on standard error), and the line in progress. Each pump of a harness stage has its own `Arc<Mutex<Tail>>`, fed the filtered bytes before redaction and before `Log::write`, so neither the redaction nor the log's cut changes what is matched; the tails are never written (R-26); `prepare`, `pack` and the scratch stages of `run_scratch` have none. `Config` gains each harness's `RateLimit`, built in `SandboxHost::new`. `RunState` gains `rate_limited: bool`. In `advance`, on `Shape::Harness` with `Some(code)`: when `code != 0` and the stage was not ended by the host (`!stage.host_ended`, R-8), `rate_limited` is set when, for a built-in, one of the standard-output tail's lines (or the line in progress) gives `ErrorEvent::message` and a pattern matches that message, or, for a harness with no `error_event`, a pattern matches one of either tail's lines. On `Shape::Pack`, `Packed::Done` ends the run `RunEnd::RateLimited` when `rate_limited`, else `Exited(code)`; every other `Packed`, `Fault` with its empty pack included, ends it as today (R-7). The tails are read after the stage's pumps are joined (F-9).

## Part E: `factory login` (K-7)

**The shape.** `Shape::Login`: the `Harness` shape's isolation, seccomp program, pasta network and `launch` with the prohibited addresses (`launch` accepts the stage `login` with addresses, as `harness`); no worker folders; the login's folder `<factory>/logins/.signing-in/<harness>/home` bound read-write at its own path and `HOME`; `TERM` passed when set; no `--setenv` of the work folder's variables. Every place that special-cases `Shape::Harness` because it runs under pasta gains `Login` (R-34): `command`'s pasta wrapper, `--unshare-net`, `track_process_one`, and the ending through `bwrap_process_one` that `RunState::end` uses for a harness (F-23); `RunState` itself is not used. Its inner command is the worker program's `login` stage: `login <export-file> <export-count> <export-args>... -- <command>...` (an export count of 0 when there is none), which runs `<command>` as a child with its own standard streams and, when it exits 0 and there is an export, runs the export with its standard output to `<export-file>` (mode 0600, created new); it exits with the command's status, or 125 when a step of its own fails.

**Spawning.** `process.rs` gains `spawn_on(command, terminal: &File)`, sharing `spawn`'s `pre_exec` (the parent-death signal and the new session keyring): the three standard streams are the terminal device's descriptor, and the process gets its own group as `spawn` gives (R-19); bubblewrap's `--new-session` then leaves the terminal no longer the sign-in program's controlling terminal, so no job-control signal stops it. `host.rs` makes the stage pieces login needs `pub(super)`: starting a stage with given streams, `poll_stage`, and ending a stage the host's way.

**The library.** `src/factory/login.rs`: `sign_in(settings: &LoginSettings, harness: &HarnessSpec, terminal: &File) -> Result<SignedIn, LoginRefusal>`, where `LoginSettings { directory, tools, program, uid, gid, passed, clock: Arc<dyn Clock>, sleep: Box<dyn FnMut(Duration)>, lock_wait: Duration, interrupt: &dyn Fn() -> Interrupt }` holds what `SandboxSettings` holds for a stage plus the injected wait and the CLI's interrupt state (`None`, `End`, `EndNow`):

1. Make `logins/` and `logins/.signing-in/` when missing (private, with setup's helpers made `pub(super)`, R-11), and `logins/<harness>` for a shared login (repaired in `keep`); take `logins/.signing-in/<harness>.lock` (opened `O_RDWR | O_CREAT | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`, mode 0600, checked with `fstat` to be a regular file, `flock` without waiting); held, or not a regular file: `LoginRefusal::Busy`.
2. Remove an earlier `logins/.signing-in/<harness>` as it is, and make it fresh with `home` and `control` (mode 0700).
3. Start the login stage (`spawn_on`) and wait for it through the injected sleep; `Interrupt::End` ends it the host's way with its grace, `Interrupt::EndNow` at once; either is `LoginRefusal::Cancelled`.
4. On status 0: `Shared`'s files read from the login's home with `read_login` (1 MiB); `Imported`'s export file the same way; `Token`: nothing (the CLI asks). Otherwise `LoginRefusal::Failed`.
5. Remove the folder, whatever happened.

`keep(directory, harness, kept)` (R-22): for `Shared`, first repair `logins/<harness>` (opened `O_DIRECTORY | O_NOFOLLOW`, made 0700 with `fchmod`; anything but a regular file at a kept name or at `auth.lock`'s name removed as it is; an empty `auth.lock` made when missing; `auth.lock` opened as the lock above is and taken with `flock` within `lock_wait` (10 seconds in production) through the injected sleep and clock, else `LoginRefusal::Busy`); then each file is written as a new file of a random name with `O_CREAT | O_EXCL | O_NOFOLLOW`, mode 0600, synced, renamed over the kept name (a failed rename is `LoginRefusal::Busy`: a Codex worker can hold a name), and the folder synced; the lock is let go (R-36).

**The CLI.** `factory login --harness <name>` is `Kind::UnlockingRead` with `--repo` refused, so it gets the terminal (F-14); `startup.rs`'s `asks_under_json` gains `login`. In order: off Linux `platform_unsupported`; an unreadable `factory.toml` `invalid_configuration` and the factory directory a link, not a folder or open to others `invalid_path`, both with `factory_run`'s data as `factory check`'s refusals have; an unknown harness or one with no login `usage_error`; the tools missing `sandbox_unavailable` with `factory_login` data (decision 13); no terminal `usage_error`; then the factory directory made when missing; `LoginRefusal::Busy` `busy`, its reason saying a Codex run may hold the login. `LoginEnvironment` opens the terminal device (`/dev/tty`, read-write, not to become the controlling terminal) itself, so the `Terminal` trait and its test fakes do not change (F-24); `terminal/unix.rs` gains `TerminalMode::save(&File)` and its `restore` (R-28). The CLI saves the mode before `sign_in` and restores it on every path. During the sign-in `interrupt` gains a login window (`interrupt.rs`, `interrupt/unix.rs`, whose new `sigaction` calls are the only new `unsafe` there): `SIGINT` sets `End`, a second `SIGINT` `EndNow` instead of re-raising; `SIGTERM` and `SIGHUP` set `EndNow`; `SIGTSTP` is ignored while the window is open (R-35); when `sign_in` returns, the mode is restored and the window closed, and a termination or hang-up then ends the CLI as it would have; after the sign-in it writes `ESC[?2004l`, `ESC[?1049l`, `ESC[?1000l`, `ESC[?1006l` and `ESC[?25h` to the terminal (R-35). After a `Token` sign-in it asks "Paste the token `claude setup-token` printed:" with echo off through the session's `Terminal`; a leading `[200~` and a trailing `[201~` (what `LineEditor` leaves of the paste markers, F-24) are removed from the answer, which must then be K-7's form, else `unlock_failed`; `keep` writes it with no line break. `LoginRefusal::Cancelled` is `cancelled`. `LoginRefusal::Failed` is `unlock_failed`; an interrupt, the end of input or an empty answer is `cancelled`; both carry `factory_login` data with `kept` false. `ok` carries `factory_login` data `{ harness, kind, kept: true }`. `usage_error` and `busy` carry none. `LoginEnvironment` (the sign-in, the terminal and the tools' lookup) is injected, as `CheckEnvironment` is.

## Part F: `factory check` And The Runnable Harnesses (K-8, K-9)

**Runnable.** `runnable_harnesses(config, allowed, path, logins: &Path, sources_allowed: &dyn Fn(&HarnessSpec) -> bool)` keeps a harness when its program is found (Cycle 07's rule), its `home_sources` are allowed, and its login is kept as a regular, non-empty file under `logins/<harness>/`, looked at without following links. The CLI's `runnable_set` gives the factory directory's `logins` and Part B's refusal.

**Checks.** `harness_checks(input: &HarnessCheckInput, config, sandbox_passed: bool, probe: &mut dyn HarnessProbe, clock: &dyn Clock) -> Vec<HarnessCheck>` (`check.rs`), `HarnessCheck { name: String, state, reason }`, after `check()` and never part of `first_problem` (F-11). `HarnessProbe::version(&mut self, harness) -> bool` is, in production, `<program> --version` run in a scratch worker's harness sandbox within 10 seconds through a new `ScratchWorker::command(inner)` beside `harness_command` (R-23). For each harness in `config.harnesses`' order: `harness:<name>` (`missing` when the program is not found, which wins; `skipped` when the sandbox did not pass; `failed` for a refused source or a failed `--version`; `ok`), then `login:<name>` for a harness with a login (`missing`; `failed` when `read_login` refuses it or it is not of K-5's shape, a token older than 365 days by its modification time and the injected clock (R-14), or Codex's folder holding anything but regular files at its kept and lock names; `ok` with "kept <n> days ago"). `CheckEnvironment` gains `harnesses: &mut dyn FnMut(&HarnessCheckInput, bool) -> Vec<HarnessCheck>`. `factory_check`'s `ready` is the sandbox's and at least one harness with every check `ok` (R-13); `CheckDto.name` becomes `String`; `check_data` appends the harness checks; `check_text` pads names to 20 columns; the schema's `ready` and top-level descriptions, the catalog's summary of `factory check` (F-24) and the help goldens change.

## Part G: `factory follow` (K-10)

`src/factory/follow.rs`:

- `choose_run(store, worker: Option<&str>) -> Result<Option<Followed>, FactoryStoreError>`, `Followed { run, worker, ended }`, among runs whose `run_progress.kind` is `run`: with a worker, its run with `ended_at` null, else its run of the latest `began_at`; without, the run with `ended_at` null and the latest `began_at`, else the latest run (R-21).
- `LogTail { offset, partial }` reads what was added to `logs/run-<id>.log` since the last read, at most 1 MiB a read, opening it each time without following links on Unix (`O_NOFOLLOW`) and plainly elsewhere; a missing log reads nothing; a log that is not a regular file is refused. It hands back whole lines and keeps the line in progress.
- `render(line) -> Vec<String>`: a line that is a JSON object whose `type` is `assistant`, `user`, `system` or `result` is shown as Claude's turns (each text block's text, `tool: <name>` per tool use, `result: <subtype>` and its `result` text), a decoded string's second and later lines indented by two spaces; any other line as it is.
- `printable(line) -> String`, applied to every line `factory follow` prints, rendered or not, after splitting at line breaks: removes the characters of Unicode's general categories Cc (but tab), Cf, Zl and Zp, from a table in `follow.rs` (R-21).

The CLI's `factory follow [--worker <name>]` (`Kind::Read`, `--repo` refused): a worker `factory.toml` does not name `usage_error`; no store or no run `ok` with `factory_follow` data `{ run: null, worker: null, text: "", ended: true }`; otherwise it prints and follows as K-10 says, with `FollowEnvironment { out, sleep, interrupted, running }` as `WatchEnvironment` is, re-reading `ended_at` once a second and stopping, with `ended` false, when `records::running` is false and the log has not grown for 10 seconds (R-30). Human output is the rendered lines; `--json` prints one envelope per new part, `text` as the log has it, decoded lossily.

## Part H: The CLI Contract (K-11)

Catalog: `factory login` (`HARNESS`: `--harness <name>`, required; `Kind::UnlockingRead`) and `factory follow` (`WORKER`: `--worker <name>`), 103 verbs, each with its taxonomy row in `docs/RFC/cli-contract.md` written in the task that adds the verb (F-17). Schemas `factory_login.schema.json` and `factory_follow.schema.json`; goldens `factory_login` (the `sandbox_unavailable` answer with its data, which a CLI test without the tools produces) and `factory_follow` (no run). `factory_check.schema.json`'s descriptions list the harness and login names and `ready`'s meaning. The internal entry's stages gain `login`, and `launch` its `--secret` option.

## Part I: The Real Run (K-12)

Done by hand in Task 10, before the final review, recorded in the ticket: a bare repository under the scratchpad, reached as `ssh://localhost/…`; `MANYHANDS_DATA_DIR` and `MANYHANDS_FACTORY_DIR` of their own; a Manyhands key for the factory whose public half the owner approves adding to `~/.ssh/authorized_keys` as `restrict,command="git-shell -c \"$SSH_ORIGINAL_COMMAND\"" <key>` (U-7); `factory setup`, whose host approval the owner gives at their terminal; an agent definition on `harness: claude`, approved with `factory approve`; a ticket in its queue; the owner's `factory login --harness claude`; `factory check`; `factory run --once`. A failure is debugged and fixed in this Cycle, logged as a ruling in the ledger, and the run repeated. The ticket's comment holds the check's output, the run's end, the published commit and a log excerpt checked to hold no login. The scratch repository, the key's line and the directories are removed afterwards with the owner's agreement.

## Testing

Library tests first; real-sandbox rows where the behaviour is the sandbox's; no SSH case (no transport changes). Fake harnesses and sign-in programs are shell scripts written by the tests (`host_tests.rs`'s `tool_script`); no real harness runs in any test.

| Test | Layer | Pins |
| --- | --- | --- |
| `factory::harness_tests::the_built_in_profiles` | unit | K-2's commands, model places, environment, logins, own folders, cleared caches, rewritten files; each harness's error event parsed from sample lines; each pattern matching its harness's sample messages inside its event and not ordinary lines ("all 429 tests passed", a tool's output echoing a limit message) |
| `factory::config_tests::harnesses_and_sandbox_paths` (E-1) | unit table | the built-ins in `harnesses`, a table adjusting a built-in, each new key's problems, `login` refused for a built-in name |
| `factory::config_tests::{harness_commands_expand, the_settings_parse}` (E-2, E-10) | unit | `model_after`, `{home}`; the built-ins in a file with no table |
| `factory::config_tests::home_sources_are_refused` | unit table | K-4's refusals, written and resolved, `~/.claude` (it holds `.credentials.json`) included |
| `factory::config_tests::runnable_harnesses_need_a_mounted_program` (E-2) | unit | program, sources and login |
| `factory::worker_tests::the_home_is_filled` | unit | `fill_home` with a temporary mounts root: copies, links as links, other types passed over, the rewrite, the links, the cleared caches (a `cache/xdg/opencode` link removed as a link), the import's environment, small bounds failing |
| `factory::host_tests::the_home_is_rebuilt` | real | a first run's leftovers gone and a second run's home holding exactly its sources and links |
| `factory::host_tests::the_login_reaches_the_harness` | real | the token in the harness's environment, in no `/proc/<pid>/cmdline` of the run's processes and `[login]` in the log after the harness prints it; the shared folder's link renewed by rename; the import in `prepare` and a failing import `prepare_failed`; a missing, empty, linked or FIFO login, a Codex file without `tokens` or a key, and a token not of K-7's form each `harness_failed` before any stage, none blocking; Codex's redaction taking only its token fields; K-5's token table, row by row: the token replaced by `factory login` between the run's start and the harness stage, the hand-over file gone after the stage starts and after a run that ended before it, a variable whose value is `--args` |
| `factory::host_tests::a_rate_limit_ends_the_run` | real, test first | K-6's rows, a long `result` event and a redacted value inside an error event included |
| `factory::login_tests::the_login_is_kept` | real | each kind with a scripted sign-in program run on a pseudo-terminal; the stage completes, and an interrupt ends it with nothing left running; a failing command keeps nothing; the folder removed; a second sign-in of the harness `Busy`; `keep`'s repair of a planted link, a FIFO and a folder at the kept name and a mode open to others; a lock held past the injected wait `Busy`; `Interrupt::End` and `EndNow` each `Cancelled` with nothing left running |
| `factory::check_tests::the_harness_checks` | unit and real | the states and their order, the age, `ready`; one real `--version` row |
| `factory::follow_tests::{which_run, following, rendering}` | unit | the choice, release and clear runs passed over, the append, a missing log, the end, the idle end, the interrupt, the rendering, and the filter on rendered and raw lines (C0, C1, ESC, U+00AD, U+061C, U+200E, U+202E, U+2028, U+2066, U+FEFF, a tag character) |
| binary `dispatcher_tests` | unit | `factory login`'s refusals and answers with an injected environment (a malformed token, a busy lock); the paste markers removed from an answer fed through `LineEditor::feed` with the escapes; `SIGTSTP` ignored in the login window; `factory follow`'s; `find("factory","login").prompts()`; E-4, E-11 |
| `tests/cli/factory.rs` | CLI | the two verbs' refusals and goldens; `factory login --non-interactive` on `tests/support/pty.rs`'s terminal with fake tools on `PATH` answering `usage_error`; `factory_check_without_the_tools` (E-5) |

## Named Edits To Pre-Existing Tests

- E-1. `factory::config_tests::harnesses_and_sandbox_paths`: every expected `harnesses` list starts with the three built-ins; rows for the new keys are added.
- E-2. `factory::config_tests::{harness_commands_expand, runnable_harnesses_need_a_mounted_program}` and `factory::pause_tests` (the call at `pause_tests.rs:887`): `HarnessSpec`'s new fields and `runnable_harnesses`' new parameters.
- E-3. `factory::sandbox_tests::{the_arguments, the_environment}`: `Prepare`'s pinned command lines gain the sources and an imported login's file; `Harness`'s gain `--args` and `launch`'s `--secret` for a token, the login folder for a shared login, and the profile's variables; rows for `Login`.
- E-4. The binary's `status_and_a_dry_run_show_harness_unavailable_for_a_harness_the_file_does_not_name`: `claude` is now a built-in, so the "no harness table" row is paused for its missing login, and the "a program the sandbox finds" row keeps a token in `logins/claude/` to be runnable.
- E-5. `tests/cli/factory.rs::factory_check_without_the_tools` and the golden `factory_check.json`: after the 18, `harness:claude`, `login:claude`, `harness:codex`, `login:codex`, `harness:opencode` and `login:opencode`, the harness checks `missing` or `skipped` and the login checks `missing`, by the machine's `PATH`.
- E-6. `factory::worker_tests`' request rows and every `RunRequest` built in a test: `home`.
- E-7. `tests/cli/inventory.rs` (`catalogued.len()` 103, `NO_INPUT`, `DATA`), `src/bin/manyhands-cli/catalog_tests.rs` (`DESIGN` and the repo rule), the goldens `help_root.json` and `help_root_text.txt`, `tests/support/cli.rs` (`CLI_CASES`).
- E-8. `tests/mutation_contract.rs` (`DATA_ROOTS`, 96) and `tests/read_contract.rs` (the problem-code enumerations, 23).
- E-9. `factory::stage_tests::{stages_and_their_statuses, launch_hands_bubblewrap_its_descriptors}`: `launch` takes the stage `login` and `--secret`.
- E-10. `factory::config_tests::the_settings_parse`: a file with no table has the three built-ins, not an empty list.
- E-11. The binary's `check_answers_before_it_runs_and_reports_what_the_checks_found`: the `factory_check` data and lines gain the harness and login checks, and `ready` its new meaning.
- E-12. The `HarnessSpec`, `SandboxSettings` and `SandboxSpec` literals in tests (`pause_tests.rs:881`, `host_tests.rs:320, 333, 2744`, `end_to_end_tests.rs:1196, 1200`, `sandbox_support.rs:121`, the binary's `dispatcher_tests.rs:1527, 2803`): the new fields, each in the task that adds them.

## Document Amendments

- D-1. RFC "Workers": the built-in profiles as K-2 gives them; the harness home's fill (K-4); the login kinds, Claude's token through bubblewrap's argument pipe and OpenCode's import in `prepare`, and the host's look at the login before a run (decisions 1, 2, 5, R-2, R-12); the redaction (decision 12); a table adjusting a built-in (decision 7); the rate-limit rule (decisions 3 and 10); the shapes (four, with `login`), what each mounts, the stage list (`login`) and the environment (the profile's variables). Cycle 07's sentence that the custom harness is the only one, and that nothing but the listed folders is mounted, are superseded. Dated, by Cycle 07b.
- D-2. RFC "The factory directory": `logins/<harness>/` holds a token, a shared folder or an export, and `logins/.signing-in/`; the `[harness.<name>]` keys of K-3; the two problem codes. RFC "The dispatcher": the set of runnable harnesses (K-9).
- D-3. RFC "Safety rails, notices and operating commands": `factory check`'s harness and login checks and `ready` (K-8); `factory login` (K-7) and `factory follow` (K-10); that logs are redacted of the run's login and that `factory follow` filters every line it prints; the definition and key checks are Cycle 08's. RFC Goals: Departure 5.
- D-4. CLI contract: the remaining rows for the two verbs (their result codes, data roots and goldens), `factory_check`'s names and `ready`, the problem codes (23), the internal stage `login` and `launch`'s `--secret`, `sandbox_unavailable` with `factory_login` data. The taxonomy rows and the count are written with their verbs (Tasks 6 and 8).
- D-5. PRD `MH-WORKER-001`: a dated note that the harness's own login is now the only credential in the sandbox, by the kinds of K-5, and that Cycle 07's note ("mounts nothing of the operator's home", PRD:446) now holds except for the `home_sources` the operator names; `MH-TRUST-001`: a dated note on the redaction and its limit; no version change, as Cycle 07's decision 23 did.

## Rulings

- R-1. **The built-ins are in `FactoryConfig.harnesses`.** One list serves the runnable set, the host and the pause, so none of them needs its own change. Cost if wrong: a caller that wanted `factory.toml`'s tables only now sees three more.
- R-2. **Codex's login is a folder mounted read-write, with links from the home.** Codex renews by a temporary file and a rename in the target's folder (F-20), which a single bind-mounted file refuses, so `logins/codex` is bound at `/run/manyhands/login` and `.codex/auth.json` and `.codex/auth.lock` in the home link there; the shared lock serialises the writes. Decision 11 accepts what a worker can then do to it. Cost if wrong: none beyond decision 11's.
- R-3. **`login` only in a custom table.** A built-in's token and imported kinds cannot be written in `factory.toml`. Cost: a built-in's login cannot be replaced without a release.
- R-4. **`model_after`.** Codex's and OpenCode's model flags belong to their subcommands, so the built-ins put `model_args` after `exec` and `run`; a custom harness keeps Cycle 07's decision 12. Cost: none beyond one field.
- R-5. **The token reaches the harness through `launch`'s pipe to bubblewrap's `--args`**, as the seccomp program already does, so it is in no argument, no mount and no stage of ours inside the sandbox; revision 1's wrapper stage looped under the test program (review 1). Cost: E-3 and E-9.
- R-6. **The profile's variables are `--setenv` pairs**; Part A refuses names that look like secrets.
- R-7. **A rate-limited run ends `RateLimited` only when `pack` packs (`Packed::Done`)**; a worker's fault with its empty pack ends as today, flagged. Cost: such a run counts.
- R-8. **A harness the host ended is never rate-limited** (decision 10), so a run that hangs and times out is counted. Revision 1 matched it.
- R-9. **A refused home source makes its harness not runnable**, not the factory's `sandbox_unavailable`; `factory check` names it. Cost: the operator learns of it from the pause and the check, not from `factory run`'s refusal.
- R-10. **`factory login`'s answers and data** as Part E says, under decision 13.
- R-11. **`factory login` makes the factory directory and `logins/<harness>` itself**, with setup's helpers made `pub(super)`, so the operator may sign in before `factory setup`.
- R-12. **A login missing before a run stops it as a host failure; the import runs in `prepare`**, so a broken login never counts (Cycle 06c's decision 15). Revision 1 let it count. Cost: none for a login that goes, since the host reads it once; a login the provider refuses counts (decision 16).
- R-13. **`ready` needs one usable harness**, not all three, since an operator uses the harnesses they have.
- R-14. **A token over 365 days old fails its check**, the length `claude setup-token` gives, by its file's modification time (the token's file is not writable by workers).
- R-15. **No new result code; two new problem codes**, `invalid_pattern` and `invalid_variable`; the home sources reuse `invalid_sandbox_path`.
- R-16. **Profile variables may not be Cycle 07's K-3 names, `TERM`, the login's variable or a secret-like name.**
- R-17. **The copy's bounds**: 1 GiB and 200,000 entries, 8 MiB per rewritten file, 60 seconds for an import, carried in the plan so a test can make them small. The planning machine's Claude sources are about 20 MB.
- R-18. **`logins/codex` is not cleaned between runs**, since removing a file while another Codex worker renews would remove its temporary file; `factory login` repairs it (Part E).
- R-19. **The login shape keeps `--new-session` and gets the terminal device's descriptor on its three streams**, in a process group of its own; U-1 checks that the sign-in programs work so.
- R-20. **`regex` is a direct dependency** (decision 14).
- R-21. **`factory follow`'s choice and output** as Part G says.
- R-22. **Kept files are written new and renamed, the folder repaired first and synced after**, never through a name a worker could have planted.
- R-23. **The harness check runs `--version` in a scratch harness sandbox**, within 10 seconds, through an injected `HarnessProbe`.
- R-24. Withdrawn in revision 2: the import is no longer checked by `factory check`, since a failed import now fails `prepare` and is never counted.
- R-25. **Redaction**: the token, Codex's four token fields (workers can write that file, so it never chooses more), and an export's string values of at least 16 characters, in every stage of the run, by each pump on its own, before the log. Cost: a short secret, a value written during the run and an encoded form are not redacted.
- R-26. **A tail per stream, fed the filtered bytes before redaction and before the log's cut**, so stdout and stderr do not splice, redaction cannot hide an error event and a flood past 64 MiB does not either; standard output's lines are kept to 64 KiB, as Claude's `result` event can be long.
- R-27. **Sources are bound with `--ro-bind-try`**, so a source removed after `factory run` started (a Nix store path collected) is passed over, not a failure of every `prepare`.
- R-28. **The CLI saves and restores the terminal's mode** around the sign-in, keeping the termios calls in `terminal/unix.rs`.
- R-29. **The runnable set is judged when `factory run` starts**, as Cycle 07 does; a `factory login` made while it runs needs a restart for a paused agent (a Known Limit), and the host's look before each run (R-12) covers a login that has gone.
- R-30. **`factory follow` ends when no dispatcher runs and the log has been idle 10 seconds**, answering that the run had not ended, so it never waits for a dead dispatcher whose process ID is not reused.
- R-31. **Every read under `logins/` opens without blocking and checks the descriptor** (`read_login`), since Codex workers can put a FIFO or a link there and the host reads on the dispatcher's only thread.
- R-32. **The token is read once, at the run's start, and handed to `launch` through a private file in the worker's control folder**, written just before the harness stage and removed by `launch` and the host, so the token redacted is the token used, whatever `factory login` does meanwhile. Revision 3's inherited pipe cannot pass pasta (F-24). The hand-over's contract is the Cycle document's token table; Task 4's design checkpoint confirms the mechanism. Cost if wrong: another mechanism (the harness stage's standard input, which pasta passes on) at the checkpoint.
- R-33. **`--args` right after `--clearenv`**, before any `--setenv`, so a variable whose value is `--args` cannot be mistaken for it.
- R-34. **The login stage is tracked and ended as a harness is**, since its process 1 is a number of pasta's namespace.
- R-35. **During a sign-in the CLI turns `SIGINT`, `SIGTERM` and `SIGHUP` into ending it, ignores `SIGTSTP`, and resets the terminal's modes after it**; `SIGKILL` cannot be handled (a Known Limit).
- R-36. **A lock not had, or a rename that fails, in `logins/codex` is `busy`**, with a reason pointing at Codex runs in progress.
- R-37. **The import runs with its caches in `/tmp`**, so nothing an earlier run left in the worker's caches is loaded while the login is in `prepare`.
- R-38. **A harness's own credential files may not be copied into a run**, so `home_sources = ["~/.claude"]` is refused rather than copying the operator's personal Claude login.

## Unverified

- U-1. `claude setup-token`, `codex login --device-auth` and `opencode --standalone auth login` work in the login shape, with the terminal device on their standard streams and no controlling terminal. The owner runs each to its first prompt at their own terminal in Task 6 and stops it; the ledger records only the kind of prompt each showed, never a code or a URL. A failure is an owner question.
- U-2. Claude Code exits non-zero when a usage limit ends a `-p` run (a third-party report; the docs do not say). If it exits 0, K-6 misses it (a Known Limit; Cycle 08 records which).
- U-3. OpenCode 2.2.1 imports an export into a fresh data folder under `--standalone` with no network, in `prepare`.
- U-4. Codex 0.154.0 accepts `-m` after `exec`, `--json` and the two `-c` overrides, in its run and its login.
- U-5. `claude -p` with `CLAUDE_CODE_OAUTH_TOKEN` and an empty home runs without a prompt (the real run shows it).
- U-6. Codex's and OpenCode's error events have the shapes K-2 gives (from their source and docs).
- U-7. Manyhands' SSH transport works through a `git-shell` forced command (the real run shows it).
- U-8. Whether Claude Code passes `CLAUDE_CODE_OAUTH_TOKEN` to the commands it runs; the Known Limit holds either way.
- U-9. That the reset sequences of R-35 undo what the sign-in screens set: the real run's `factory login --harness claude` shows it for Claude Code (K-12); Codex's and OpenCode's wait for Cycle 08.

## Alternatives Rejected

- Claude's `.credentials.json` shared read-write (decision 1): its refresh rotates, and its own coordination works within one config folder only.
- A copy of each login per run, written back after it: a refresh is lost or a worker's file is trusted.
- The script's one regex, and matching the last lines of raw output (decisions 3 and 10).
- A wrapper stage inside the harness's sandbox (R-5).
- A marker for a login that failed inside a run, which a worker could forge (R-12).
- The harness and login checks in `check()` (they would gate `factory run`).
- Judging the runnable set at each tick (R-29): it changes Cycle 06's dispatcher for a case a restart covers.

## Risks

- The harnesses change their flags, files, events and messages without notice; decision 7 lets `factory.toml` follow them.
- U-1: a sign-in program that needs a controlling terminal would need `--new-session` dropped from the login shape (an owner question).
- Codex's renewal race (decision 5) shows only under concurrent Codex workers.

## Amendments In Execution

Recorded at review-ready, 2026-12-11; the execution ledger (`docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md` on the ticket branch) holds each in full. Not independently reviewed as a document.

- **The design checkpoints.** Task 4: a real-sandbox experiment through pasta and bubblewrap confirmed Part C's hand-over (the private file in the control folder, read and removed by `launch`, the pipe to `--args` right after `--clearenv`); the checkpoint review added rows for `launch` failing to get the token, the file removed on every path a stage ends (the `Stage` owns it), and an environment check that names the harness by its process name. Task 6 (U-1): the owner ran `claude setup-token` and `opencode --standalone auth login` to completion in the login shape on their own terminal; `--new-session` stays (R-19); Codex was skipped (decision 21).
- **Rulings.** P-1: the verb and data-root counts move in two steps (102 and 95 after Task 6, 103 and 96 after Task 8). T1-1: one binary test red from Task 1 until Task 2's login rule. T2-1: the home sources' refusal is stricter than K-4's words in two places, as `prepare`'s binds need. T4-1: the host removes the hand-over file when the stage completes or is dropped, never at the spawn. T8-1: one assertion added to a pre-existing test for this Cycle's verb. T8-2: `factory follow` splits lines at `\n` only. F-1: no second fix wave; one RFC sentence (a custom login file named `auth.lock`) left to the owner.
- **Part B.** A not-yet-existing credential file is judged on its resolved path too, through the longest existing ancestor (a linked `~/.claude`).
- **Part E, from the real run and the final review.** The token prompt names the long-lived token the login command printed after the sign-in, not the sign-in page's code; the answer is trimmed of white space; `SIGQUIT` ends the sign-in as `SIGTERM` does; a guard restores the terminal's mode on a panic; human output heads `unlock_failed` and `busy` with the sign-in's own words; a custom `login.files` entry named `auth.lock` is refused.
- **Part G.** The idle end comes at exactly 10 waits; `open_log` refuses anything but a regular file before opening it; Claude's `rate_limit_event` line renders as `rate limit: <status>`.
- **Platforms.** Items dead off Linux in Tasks 5 and 7 and the final review gated or expected; new `unsafe` only in the three allowed files.
- **Unverified items.** U-1 shown for Claude Code and OpenCode; U-5 and U-7 shown by the real run; U-2, U-3, U-4, U-6 and U-8 stay for Cycle 08; U-9 shown for Claude Code only.

