---
id: 01M9JY3F2ZCGX00VFHNJ9HHV68
title: 'Wave 07 Cycle 07b Design: Harnesses, Harness Homes And Logins'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07b Design: Harnesses, Harness Homes And Logins

Ticket: vh-d0s9y (`01M9EE16APYM6HHEE4M2N6DSK2`). Cycle document: [Cycle 07b](../Cycles/wave-07-cycle-07b-harnesses-and-logins.md). Plan: [Cycle 07b implementation plan](2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md).

Status: **draft**, revision 1, 2026-12-11. Not yet independently reviewed. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-12 is built on Cycle 07's sandbox and host. It changes no Cycle 07 outcome table row (K-7, K-8 of Cycle 07) except as the named edits say, adds no result code, and adds two `factory.toml` problem codes. A finding that would change the contract, a decision or acceptance goes to the owner.

## Conventions

- File and line references are to the branch at `99e58670` (main `6a8734a8`).
- "The home" is a run's `workers/<worker>/home`; "the operator's home" is the dispatcher's `HOME`.
- "Real" marks a test that starts real sandboxes through `sandbox_support::SandboxKit` and fails, not skips, under Devenv (Cycle 07's AGENTS.md sentence).
- Ruling numbers R-n are this design's; Cycle 07's rulings are named "Cycle 07's R-n".

## Baseline Facts

F-1. `HarnessSpec { name, command, model_args }` (`src/factory/config.rs:162-173`); `expand(prompt, worktree, model)` fills `{prompt}` and `{worktree}` in one pass and puts `model_args` with `{model}` right after the program (`config.rs:181-199`).

F-2. The reader allows only `command` and `model_args` in a `[harness.<name>]` table; any other key is `unknown_key`, a missing `command` is `missing_key` (`Reader::harness`, `config.rs:1037-1069`); arguments are checked by `Reader::arguments` and `valid_argument` (`config.rs:1072-1110`, `229`). No harness name is reserved.

F-3. `runnable_harnesses(config, allowed, path)` iterates `config.harnesses` only (`config.rs:427-443`); its callers are the CLI's `runnable_set` (`src/bin/manyhands-cli/dispatcher.rs:560-572`), `config_tests.rs:1412, 1420, 1438` and `pause_tests.rs:887`.

F-4. The host's harnesses are `config.harnesses` by name (`src/bin/manyhands-cli/dispatcher.rs:651-655`, in `sandbox_settings`); `Config::spawn_stage` looks the run's harness up and expands it (`src/factory/host.rs:722-741`).

F-5. `Shape { Prepare, Harness, Pack }` (`src/factory/sandbox.rs:196-204`). Mounts are written per shape in `bwrap_arguments` (`sandbox.rs:587-…`); the harness's folders are `HARNESS_FOLDERS` (`sandbox.rs:181`). The harness's command runs directly inside bubblewrap (`inner_command`, `sandbox.rs:460-476`); `prepare` and `pack` run `PROGRAM_IN_SANDBOX <stage>`. The sandbox's environment is `--clearenv` then one `--setenv` per variable on bubblewrap's command line (`sandbox.rs:615-617`), from `sandbox_environment` (`sandbox.rs:531-560`).

F-6. `prepare_work` empties the home inside the `prepare` sandbox (`src/factory/worker.rs:466-492`), called from `prepare_worker` (`worker.rs:227`), which the `prepare` stage runs (`src/factory/stage.rs:410`).

F-7. `RunRequest { run, worker, identity, folders, ticket, primary, prompt, harness, model }` (`worker.rs:53-73`), written by the host to `exchange/<worker>/in/request` and read by `prepare` and `pack`.

F-8. The internal stages are `launch`, `prepare`, `pack` and `probe` (`stage.rs:250-253`).

F-9. Two pumps per stage copy its standard output and error through `Filter` (escape sequences and controls removed) into the log (`host.rs:394-407`, `831-839`); a stage's pumps are joined before its end is acted on (`host.rs:583-588`). `RunState::advance` takes the harness's status from `harness_status` and starts `pack`; `pack`'s `Packed::Done` ends the run `RunEnd::Exited(code)` (`host.rs:988-1018`).

F-10. `RunEnd::RateLimited` exists (`worker.rs:176-187`) and only the test host produces it (`worker.rs:675, 698`); the dispatcher consumes it (`src/factory/run/after.rs:99`, `src/factory/rails.rs:94, 244`).

F-11. `check()` runs `LEADING` then `PROBES`, 18 names (`src/factory/check.rs:38`, `stage.rs:44`); `CheckReport::first_problem` (`check.rs:119-123`) is `factory run`'s start check (`src/bin/manyhands-cli/dispatcher.rs`, `sandbox_settings`). `CheckDto.name` is `&'static str` (`dispatcher.rs:2027-2031`).

F-12. The `keys` probe requires `<factory>/logins` to be invisible in the sandbox (`check.rs:794-809`); the `home` probe requires an empty `HOME` in the probe's scratch worker (`stage.rs:732-736`).

F-13. `CREDENTIAL_PATHS` holds 22 paths under the home, among them `.claude`, `.claude.json`, `.codex`, `.local/share/opencode`, `.config/opencode`, `.cache/opencode` and `.local/state/opencode` (`config.rs:281-304`).

F-14. `Terminal::ask(prompt, echo)` returns a zeroizing answer or `None` when cancelled (`src/bin/manyhands-cli/terminal.rs:12-18`); a command that needs a terminal checks `session.interactive` (`src/bin/manyhands-cli/admin.rs:581`).

F-15. `factory status --watch` is `answer_watch` with `WatchEnvironment { out, sleep, interrupted }`, a one-second interval, ended by an interrupt (`src/bin/manyhands-cli/dispatcher.rs:1695-1806`).

F-16. The store's `runs` table holds `id`, `worker`, `began_at`, `ended_at` and `result` (`src/factory/store.rs:579-581`). A run's log is `logs/run-<id>.log`, opened append-only, mode 0600, without following links (`host.rs:211`, `1197-1203`).

F-17. 101 verbs are catalogued (`tests/cli/inventory.rs:523`); the factory's verbs are `CommandSpec`s (`src/bin/manyhands-cli/catalog.rs:1521-1585`). Goldens are asserted by `tests/support/cli.rs` (`CLI_CASES`), and every data root needs one (`tests/mutation_contract.rs`, `DATA_ROOTS`).

F-18. `ConfigProblemCode::ALL` has 21 codes (`config.rs:500-…`), published in `factory_setup`, `factory_run` and `factory_status`'s schemas.

F-19. `regex` is in `Cargo.lock` through another crate and is not a direct dependency.

F-20. Codex writes `auth.json` through a temporary file in the target's folder and a rename; it follows a link at `$CODEX_HOME/auth.json` to its target and keeps the link; its cross-process lock is `$CODEX_HOME/auth.lock`, opened through any link (openai/codex `codex-rs/login/src/auth/storage.rs:177-222, 366-388`, `storage_file.rs:10-67`, read 2026-12-11).

F-21. Claude Code reads `CLAUDE_CODE_OAUTH_TOKEN` before stored credentials; `claude setup-token` prints a one-year token and saves nothing; `claude -p` shows no trust dialog (Claude Code's authentication and permissions docs, read 2026-12-11).

F-22. OpenCode 2.2.1's `run` has no `--dir`; `--standalone` runs a private server; `opencode auth export [<target>]` prints the stored credentials as JSON; `opencode auth import [<file>]` reads them back (`--help` on the planning machine).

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
    /// As written: absolute, or starting `~/`.
    pub home_sources: Vec<String>,
    /// Relative to the home.
    pub rewrite: Vec<PathBuf>,
    /// Relative to the home: where its `home_sources` may lie despite `CREDENTIAL_PATHS`.
    pub own_folders: Vec<PathBuf>,
}

pub enum Login {
    /// The command's output is a token the operator pastes; given as `variable`.
    Token { command: Vec<String>, variable: String },
    /// The command leaves `files` (relative to the login's home); each is kept and linked, with `links`.
    Shared { command: Vec<String>, files: Vec<PathBuf>, links: Vec<PathBuf> },
    /// The command signs in; `export` prints the login, `import` takes it back.
    Imported { command: Vec<String>, export: Vec<String>, import: Vec<String> },
}
```

A new module `src/factory/harness.rs` holds `built_in_harnesses() -> [HarnessSpec; 3]` with K-2's values, and `RateLimit` (a `regex::RegexSet` built case-insensitive from a harness's patterns, R-20). `expand` takes `model_after` into account (R-4); `HarnessSpec::environment_for(home: &Path) -> Vec<(OsString, OsString)>` fills `{home}`.

The reader (R-1): `Reader::harnesses` reads the tables as today; a table whose name is a built-in's starts from that built-in and each key it sets replaces the built-in's (a `command` it sets also resets `model_after` to 1); `login` in such a table is `unknown_key` (R-3). `command` stays required for any other name. `FactoryConfig.harnesses` is the three built-ins, in K-2's order, adjusted, then the custom harnesses in the file's order; `FactoryConfig::without_file()` holds the three built-ins. New key checks:

| Key | Type | Check | Problem |
| --- | --- | --- | --- |
| `environment` | table of strings | names `[A-Z_][A-Z0-9_]*` and none of `PASSED_VARIABLES`, `SET_VARIABLES`, `ABSENT_VARIABLES` or `TERM` (R-16); values no control character, no brace but `{home}` | `invalid_variable` |
| `rate_limit_patterns` | array of strings | at most 32, each at most 1 KiB, each compiles | `invalid_pattern` |
| `home_sources` | array of strings | absolute, or starting `~/`; no `..` component | `invalid_sandbox_path` |
| `rewrite` | array of strings | relative, no `..` | `invalid_sandbox_path` |
| `login` (custom) | inline table `command`, `files` | `command` as `command` without placeholders; `files` at least one, relative, no `..` | `invalid_command`, `invalid_sandbox_path`, `empty_list` |

A wrong TOML type is `wrong_type` as everywhere. `ConfigProblemCode` gains `InvalidPattern` and `InvalidVariable` after `InvalidSandboxPath` (23 codes, R-15), and the three schemas' enumerations grow. `CONFIG_TEMPLATE` gains the keys, commented.

## Part B: The Harness Home (K-4)

**Refusal.** `refuse_home_sources(harness, roots: &RefusedRoots) -> Result<Vec<HomeSource>, Vec<ConfigProblem>>` (`config.rs`, beside `refuse_sandbox_paths`). For each entry, `~/` is the operator's home; the written path must lie under the home, must not be or hold the home, and must not be, hold or lie in the factory directory, the data directory, a `CREDENTIAL_PATHS` entry other than the harness's `own_folders`, or one of the harness's login files (`Shared.files`, and `.claude/.credentials.json` for `claude`); its resolved path must not lie in any of those either (it may lie outside the home, as a Nix store file does). A missing entry is left out. `HomeSource { source: PathBuf /* resolved */, target: PathBuf /* relative to the home */ }`. A refusal is a problem at `harness.<name>.home_sources[<index>]` that makes the harness not runnable (R-9, Part F).

**The request.** `RunRequest` gains `home: HomePlan` (`#[serde(default)]`):

```rust
pub struct HomePlan {
    pub operator_home: PathBuf,
    /// In mount order: the n-th is at `/run/manyhands/sources/<n>` in `prepare`.
    pub targets: Vec<PathBuf>,
    pub rewrite: Vec<PathBuf>,
    /// A shared login's links: each path in the home becomes a link to `/run/manyhands/login/<file name>`.
    pub links: Vec<PathBuf>,
}
```

The host fills it in `start_run` from the harness and `SandboxSettings`, which gains `operator_home: PathBuf` and `home_sources: BTreeMap<String, Vec<HomeSource>>` (the allowed ones, by harness; the CLI's `sandbox_settings` computes them).

**The mounts.** `SandboxSpec` gains `sources: &[PathBuf]`; for `Prepare` only, `bwrap_arguments` binds each read-only at `/run/manyhands/sources/<n>` after the worker's folders.

**The fill.** `prepare_worker` calls `fill_home(&request.home, home)` after `prepare_work` (`worker.rs`): for each target, walk `/run/manyhands/sources/<n>` without following links and without a descriptor per level (as `prepare_work` walks), copying folders (mode `u+rwx`), regular files (mode kept, `u+rw` added) and links (their target text as it is) to `home/<target>`, making missing parents; other file types are passed over; more than 1 GiB or 200,000 entries in all fails the step (R-17). Then for each `rewrite` path that was copied and is a regular file of at most 8 MiB, every `<operator_home>/` becomes `<home>/`, byte for byte. Then each `links` entry becomes a link to `/run/manyhands/login/<its file name>`, its parent made. A failure is `prepare`'s failure (`failed:prepare_failed`).

## Part C: The Login In A Run (K-5)

**Mounts.** `SandboxSpec` gains `login: Option<LoginMount>`:

```rust
pub enum LoginMount {
    /// `--ro-bind source /run/manyhands/login/<file name>`.
    File(PathBuf),
    /// `--bind source /run/manyhands/login`.
    Folder(PathBuf),
}
```

`Harness` only; bound after the worker's folders. Token: `File(logins/<h>/token)`; imported: `File(logins/<h>/auth.json)`; shared: `Folder(logins/<h>)` (R-2). The `keys` probe's `<factory>/logins` stays invisible (F-12): nothing is bound at its own path.

**The `harness` stage** (R-5). `inner_command` for `Harness` becomes the worker program: `harness [--set <NAME> <FILE>] [--before <COUNT> <ARG>...] -- <command>...`, through `WorkerProgram::invocation` as the other stages. The stage reads `<FILE>` (a regular file, at most 16 KiB, trailing white space dropped) into `<NAME>`; runs the `COUNT` arguments of `--before` as a child with standard input `/dev/null`, its output to its own, waiting at most 60 seconds; and then replaces itself with `<command>` (`exec`), so the harness is the stage's process and Cycle 07's completion (A-3) and ending (K-8) apply to it unchanged. Any failure before the `exec` exits 125 after one line on standard error naming the step (R-12). Token: `--set CLAUDE_CODE_OAUTH_TOKEN /run/manyhands/login/token`; imported: `--before 4 opencode --standalone auth import /run/manyhands/login/auth.json`.

**Environment** (R-6). The profile's `environment_for(home)` is added after `sandbox_environment`'s variables for `Harness` alone, as `--setenv` pairs: they are not secrets. The login is never in a `--setenv`, an argument or the dispatcher's environment of a stage.

## Part D: Rate Limits (K-6)

`host.rs` gains `Tail`: the last 40 complete lines, each cut to 4 KiB, and the line in progress, fed the bytes the filter gives the log. `start_captured` gives the harness stage's two pumps one `Arc<Mutex<Tail>>`; `prepare` and `pack` have none. `RunState` gains `rate_limited: bool`. In `advance`, on `Shape::Harness` with `Some(code)`: when `code != 0` (a signal's status included, whoever sent it, R-8) and the harness's `RateLimit` matches one of the tail's lines or the line in progress, `rate_limited` is set. On `Shape::Pack`, `Packed::Done` ends the run `RunEnd::RateLimited` when `rate_limited`, else `Exited(code)`; every other `Packed` ends it as today (R-7). The tail is read after the stage's pumps are joined (F-9). `Config` gains the compiled `RateLimit` per harness, built once in `SandboxHost::new`.

## Part E: `factory login` (K-7)

**The shape.** `Shape::Login`: the `Harness` shape's isolation, seccomp program, pasta network and `launch` with the prohibited addresses; no worker folders; a login folder `<factory>/logins/.signing-in-<harness>` bound read-write at its own path, `HOME` its `home`, `TERM` passed when set; standard input, output and error inherited from the CLI instead of piped (R-19 keeps `--new-session`). Its inner command is the worker program's `login` stage: `login [--export <FILE> <COUNT> <ARG>...] -- <command>...`, which runs `<command>` as a child with the inherited streams and, when it exits 0 and `--export` is given, runs the export with its standard output to `<FILE>` (mode 0600, created new); it exits with the command's status, or 125 when a step of its own fails.

**The library.** `src/factory/login.rs`: `sign_in(settings: &LoginSettings, harness: &HarnessSpec) -> Result<SignedIn, LoginRefusal>` makes the login folder fresh (an earlier one removed without following links), starts the login stage with Cycle 07's stage start (`start_captured` with inherited streams) and waits for it, ending it Cycle 07's way when the CLI is interrupted; on status 0 it returns what is to be kept: `Shared`'s files read from the login's home with `O_NOFOLLOW`, each a regular file of at most 1 MiB; `Imported`'s export file the same way; for `Token`, nothing (the CLI asks). `keep(directory, harness, files)` writes each into `logins/<harness>/` (R-22): a new file of a random name with `O_CREAT | O_EXCL | O_NOFOLLOW`, mode 0600, synced, then renamed over the kept name. The login folder is removed at the end, whatever happened.

**The CLI.** `factory login --harness <name>` (`Kind::Read`, `--repo` refused): off Linux `platform_unsupported`; not interactive (`session.interactive` false) `usage_error` with `factory_login` data (R-10); an unknown harness or one with no login `usage_error`; a `factory.toml` the reader refuses `invalid_configuration`; the factory directory and `logins/<harness>` made private when missing with setup's rules, `invalid_path` when one is a link, not a folder, or open to others (R-11); the tools missing `sandbox_unavailable`. A login command that exits non-zero, or a token prompt cancelled, is `cancelled` and keeps nothing. For a token, after the command exits 0 the CLI asks "Paste the token `claude setup-token` printed:" with echo off; the answer must be one line of printable ASCII without spaces, at most 4 KiB. The answer is `ok` with `factory_login` data `{ harness, kind, kept }`. `LoginEnvironment` (the sign-in and the terminal) is injected, as `CheckEnvironment` is.

## Part F: `factory check` And The Runnable Harnesses (K-8, K-9)

**Runnable.** `runnable_harnesses(config, allowed, path, logins: &Path, home_sources: &dyn Fn(&HarnessSpec) -> bool)` keeps a harness when its program is found (Cycle 07's rule), its `home_sources` are allowed, and its login is kept: for `Token` `token`, for `Imported` `auth.json`, for `Shared` each `files` name, each a regular non-empty file under `logins/<harness>/`, looked at without following links. The CLI's `runnable_set` gives the factory directory's `logins` and the refusal of Part B.

**Checks.** `harness_checks(input, config, sandbox_passed, sleep, clock) -> Vec<HarnessCheck>` (`check.rs`), with `HarnessCheck { name: String, state, reason }`, after `check()` and never part of `first_problem` (F-11). For each harness in `config.harnesses`' order: `harness:<name>` as K-8 says, the `--version` run in the scratch worker's harness sandbox (`ScratchWorker::harness_command`, `host.rs:1531`) within 10 seconds (R-23); `login:<name>` for a harness with a login: `missing`, `ok` with "kept <n> days ago" (from the kept file's modification time and the injected clock), `failed` past 365 days for a token (R-14), and for an imported login `failed` when `<import>` fails in the scratch harness sandbox with the kept file mounted (R-24). Reasons name no path and quote no tool output. `factory_check`'s `ready` is the sandbox's and at least one harness with every check `ok` (R-13). `CheckDto.name` becomes `String`; `check_data` appends the harness checks.

## Part G: `factory follow` (K-10)

`src/factory/follow.rs`:

- `choose_run(store, worker: Option<&str>) -> Result<Option<Followed>, FactoryStoreError>`, `Followed { run, worker, ended }`: with a worker, its run with `ended_at` null, else its run of the latest `began_at`; without, the run with `ended_at` null and the latest `began_at`, else the latest run (R-21).
- `LogTail { offset }` reads what was added to `logs/run-<id>.log` since the last read, opening it each time with `O_NOFOLLOW`, at most 1 MiB per read.
- `render(line) -> String`: a line that is a JSON object whose `type` is `assistant`, `user`, `system` or `result` is shown as Claude's turns: each text block's text, `tool: <name>` per tool use, `result: <subtype>` and its `result` text; anything else as it is.

The CLI's `factory follow [--worker <name>]` (`Kind::Read`, `--repo` refused): a worker `factory.toml` does not name `usage_error`; no store or no run `ok` with `factory_follow` data `{ run: null, worker: null, text: "", ended: true }`; otherwise it prints the log and follows it as K-10 says, with `FollowEnvironment { out, sleep, interrupted }` as `WatchEnvironment` is, re-reading `ended_at` once a second. Human output is the rendered lines; `--json` prints one envelope per new part, `text` as the log has it.

## Part H: The CLI Contract (K-11)

Catalog: `factory login` (`HARNESS`: `--harness <name>`, required) and `factory follow` (`WORKER`: `--worker <name>`), 103 verbs. Schemas `factory_login.schema.json` and `factory_follow.schema.json`; goldens `factory_login` (the non-interactive `usage_error` with its data, which a test without a terminal produces) and `factory_follow` (no run). `factory_check.schema.json`'s `name` description lists the harness and login names. The internal entry's stages gain `harness` and `login`.

## Part I: The Real Run (K-12)

Done by hand at the end, recorded in the ticket: a bare repository `~/scratch/factory-07b.git` on the planning machine, reached as `ssh://localhost/…`; `MANYHANDS_DATA_DIR` and `MANYHANDS_FACTORY_DIR` of their own under the scratchpad; a Manyhands key for the factory whose public half the owner approves adding to `~/.ssh/authorized_keys` (decision 8); `factory setup`; an agent definition on `harness: claude`, approved with `factory approve`; a ticket in its queue; the owner's `factory login --harness claude`; `factory check`; `factory run --once`; the ticket's comment holds the check's output, the run's end, the published commit and a log excerpt. The scratch repository, key line and directories are removed afterwards with the owner's agreement.

## Testing

Library tests first; real-sandbox rows where the behaviour is the sandbox's; no SSH case (no transport changes). Fake harnesses are shell scripts written by the tests (`host_tests.rs`'s `tool_script`); no real harness runs in any test.

| Test | Layer | Pins |
| --- | --- | --- |
| `factory::harness_tests::the_built_in_profiles` | unit | K-2's commands, model places, environment, logins, own folders, rewritten files and that each pattern matches its harness's sample messages and not ordinary output |
| `factory::config_tests::harnesses_and_sandbox_paths` (E-1) | unit table | the built-ins in `harnesses`, a table adjusting a built-in, each new key's problems, `login` refused for a built-in name |
| `factory::config_tests::harness_commands_expand` (E-2) | unit | `model_after`, `{home}` |
| `factory::config_tests::home_sources_are_refused` | unit table | Part B's refusals, written and resolved |
| `factory::config_tests::runnable_harnesses_need_a_mounted_program` (E-2) | unit | program, sources and login |
| `factory::stage_tests::the_home_is_rebuilt` | real | a first run's leftovers gone, the sources copied, links kept, other types passed over, the rewrite, the login's links, the bounds |
| `factory::host_tests::the_login_reaches_the_harness` | real | the token in the harness's environment and in no `/proc/<pid>/cmdline` of the run; the shared folder's link renewed by rename; the import before the harness; a missing login fails the stage |
| `factory::host_tests::a_rate_limit_ends_the_run` | real, test first | K-6's rows: matched and non-zero, matched and 0, not matched, a signal, a `pack` fault, `prepare`'s output not matched |
| `factory::login_tests::the_login_is_kept` | real | each kind with a fake login program; a failing command keeps nothing; the folder removed; `keep`'s refusal of a planted link |
| `factory::check_tests::the_harness_checks` | unit and real | the states, the age, `ready` |
| `factory::follow_tests::{which_run, following}` | unit | the choice, the append, the end, the interrupt, the rendering |
| binary `dispatcher_tests` | unit | `factory login`'s refusals and answers with an injected environment; `factory follow`'s; E-4 |
| `tests/cli/factory.rs` | CLI | the two verbs' refusals and goldens; `factory_check_without_the_tools` (E-5) |

## Named Edits To Pre-Existing Tests

- E-1. `factory::config_tests::harnesses_and_sandbox_paths`: every expected `harnesses` list starts with the three built-ins; rows for the new keys are added.
- E-2. `factory::config_tests::{harness_commands_expand, runnable_harnesses_need_a_mounted_program}` and `factory::pause_tests` (the call at `pause_tests.rs:887`): `HarnessSpec`'s new fields and `runnable_harnesses`' new parameters.
- E-3. `factory::sandbox_tests::{the_arguments, the_environment}`: the `Harness` shape's pinned command lines run the `harness` stage and gain the login mount and the profile's variables; `Prepare`'s gain the sources.
- E-4. The binary's `status_and_a_dry_run_show_harness_unavailable_for_a_harness_the_file_does_not_name`: `claude` is now a built-in, so the "no harness table" row is paused for its missing login, and the "a program the sandbox finds" row keeps a token in `logins/claude/` to be runnable.
- E-5. `tests/cli/factory.rs::factory_check_without_the_tools` and the golden `factory_check.json`: the three `harness:` checks `skipped` and the three `login:` checks `missing` follow the 18.
- E-6. `factory::worker_tests`' request rows: `RunRequest`'s `home`.
- E-7. `tests/cli/inventory.rs` (`catalogued.len()` 103, `NO_INPUT`, `DATA`), `src/bin/manyhands-cli/catalog_tests.rs` (`DESIGN` and the repo rule), the goldens `help_root.json` and `help_root_text.txt`, `tests/support/cli.rs` (`CLI_CASES`).
- E-8. `tests/mutation_contract.rs` (`DATA_ROOTS`, 96) and `tests/read_contract.rs` (the problem-code enumerations, 23).
- E-9. Any `factory::host_tests` row whose harness command or log text the `harness` stage changes; the plan's Task 0 lists them by name before any edit.

## Document Amendments

- D-1. RFC "Workers": the built-in profiles as K-2 gives them; the harness home's fill (K-4); the login kinds and that Claude's is a token and OpenCode's imported (decisions 1, 2, 5, R-2); a table adjusting a built-in (decision 7); the rate-limit rule (decision 3); Cycle 07's amendment's sentence that the custom harness is the only one is superseded. Dated, by Cycle 07b.
- D-2. RFC "The factory directory": `logins/<harness>/` holds a token, a shared folder or an export; the `[harness.<name>]` keys of K-3; the two problem codes.
- D-3. RFC "Safety rails, notices and operating commands": `factory check`'s harness and login checks and `ready` (K-8); `factory login` (K-7) and `factory follow` (K-10) in the command table's words; the definition and key checks are Cycle 08's.
- D-4. CLI contract: the two verbs' taxonomy rows and the counts (103), their data roots and goldens, `factory_check`'s names, the problem codes (23), the internal stages `harness` and `login`.
- D-5. PRD `MH-WORKER-001`: a dated note that the harness's own login is now the only credential in the sandbox, by the kinds of K-5 (no version change, as Cycle 07's decision 23 did).

## Rulings

- R-1. **The built-ins are in `FactoryConfig.harnesses`.** One list serves the runnable set, the host and the pause, so none of them needs its own change. Cost if wrong: a caller that wanted `factory.toml`'s tables only now sees three more.
- R-2. **Codex's login is a folder mounted read-write, with links from the home.** Codex renews by a temporary file and a rename in the target's folder (F-20), which a single bind-mounted file refuses, so `logins/codex` is bound at `/run/manyhands/login` and `.codex/auth.json` and `.codex/auth.lock` in the home link there; the shared lock serialises the writes. Cost if wrong: the owner prefers an API key, or one Codex worker at a time, over a folder Codex workers can write.
- R-3. **`login` only in a custom table.** A built-in's token and imported kinds cannot be written in `factory.toml`. Cost: a built-in's login cannot be replaced without a release.
- R-4. **`model_after`.** Codex's and OpenCode's model flags belong to their subcommands, so the built-ins put `model_args` after `exec` and `run`; a custom harness keeps Cycle 07's decision 12. Cost: none beyond one field.
- R-5. **Every harness runs through the `harness` stage**, one path for setting the login and running the import, which then `exec`s the harness so nothing of Cycle 07's process handling changes. Cost: E-3 and E-9's edits.
- R-6. **The profile's variables are `--setenv` pairs**; they hold no secret, unlike the login.
- R-7. **A rate-limited run whose `pack` faults ends as today**, with the empty pack and the flag: the worker's fault outweighs the limit. Cost: such a run counts.
- R-8. **A harness the host ended is matched too**, so a run that waited on a limit until its timeout is rate-limited, as Cycle 06c's "RateLimited wins" expects. Cost: a timed-out run whose last lines name a limit is not counted.
- R-9. **A refused home source makes its harness not runnable**, not the factory's `sandbox_unavailable`; `factory check` names it. Cost: the operator learns of it from the pause and the check, not from `factory run`'s refusal.
- R-10. **`factory login`'s refusals**: `usage_error` for no terminal, an unknown harness or one with no login; `cancelled` for a login that did not finish. The non-interactive refusal carries `factory_login` data so that a test without a terminal produces the golden. Cost: a new code later if callers need to tell these apart.
- R-11. **`factory login` makes the factory directory and `logins/<harness>` itself**, with setup's rules, so the operator may sign in before `factory setup`.
- R-12. **A login that fails inside a run counts as a run.** Code inside the sandbox cannot write the host's marker, and a marker the worker's side could write the harness could forge to escape the rails. Cost: a broken import burns runs until `factory check` shows it.
- R-13. **`ready` needs one usable harness**, not all three, since an operator uses the harnesses they have.
- R-14. **A token over 365 days old fails its check**, the length `claude setup-token` gives.
- R-15. **No new result code; two new problem codes**, `invalid_pattern` and `invalid_variable`; the home sources reuse `invalid_sandbox_path`.
- R-16. **Profile variables may not be Cycle 07's K-3 names or `TERM`**, so `factory.toml` cannot undo the sandbox's environment.
- R-17. **The copy's bounds**: 1 GiB and 200,000 entries, 8 MiB per rewritten file. The planning machine's Claude sources are about 20 MB.
- R-18. **`logins/codex` is not cleaned between runs**: removing a file while another Codex worker renews would remove its temporary file. A Known Limit instead.
- R-19. **The login shape keeps `--new-session`**; U-1 checks that the sign-in programs work without a controlling terminal.
- R-20. **`regex` becomes a direct dependency**, already in `Cargo.lock` through another crate; it runs in linear time. Cost if wrong: patterns become plain text.
- R-21. **`factory follow`'s choice and output** as Part G says.
- R-22. **Kept files are written new and renamed**, never through a name a worker could have planted (`logins/codex` is writable by Codex workers).
- R-23. **The harness check runs `--version` in a scratch harness sandbox**, within 10 seconds.
- R-24. **An imported login is checked by importing it** in a scratch harness sandbox, within 60 seconds, since a failed import costs a run (R-12).

## Unverified

- U-1. `claude setup-token`, `codex login --device-auth` and `opencode auth login` work in the login shape, with a terminal on their standard streams and no controlling terminal. The plan's Task 6 runs each to its first prompt by hand and stops it, before the stage is finished; a failure is an owner question.
- U-2. Claude Code exits non-zero when a usage limit ends a `-p` run (a third-party report; the docs do not say). If it exits 0, K-6 misses Claude's limits; the run counts.
- U-3. OpenCode 2.2.1's export imports into a fresh data folder under `--standalone`.
- U-4. Codex 0.154.0 accepts `-m` after `exec` and the two `-c` overrides.
- U-5. `claude -p` with `CLAUDE_CODE_OAUTH_TOKEN` and an empty home runs without a prompt (the real run shows it).

## Alternatives Rejected

- Claude's `.credentials.json` shared read-write (decision 1): its refresh rotates, and its own coordination works within one config folder only.
- A copy of each login per run, written back after it: a refresh is lost or a worker's file is trusted.
- The script's one regex (decision 3).
- A marker for a login that failed inside a run (R-12).
- The harness and login checks in `check()` (they would gate `factory run`).

## Risks

- The harnesses change their flags, files and messages without notice; decision 7 lets `factory.toml` follow them.
- U-1: a sign-in program that needs a controlling terminal would need `--new-session` dropped from the login shape (an owner question).
- Codex's renewal race (decision 5) shows only under concurrent Codex workers.
