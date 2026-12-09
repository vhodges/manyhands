---
id: 01M9EHD0FNDB2AXT0BD8F6Q0FY
title: 'Wave 07 Cycle 07 Design: Workers In A Sandbox'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07 Design: Workers In A Sandbox

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`). Cycle document: [Cycle 07](../Cycles/wave-07-cycle-07-workers-sandbox.md). Plan: [Cycle 07 implementation plan](2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

Status: **draft**, revision 1, 2026-12-09. Not yet independently reviewed or approved. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-13 are built: a sandbox builder, the worker's side run as an internal stage of `manyhands-cli`, a worker host behind Cycle 06b's `WorkerHost`, a pack format with no deltas and its scan, the new `factory.toml` keys, `factory check`, and `factory run` given its host. The Cycle document governs where the two differ. The changes to existing commands are the ones the Cycle document lists: `factory run` gains a refusal and starts workers, `factory status` shows a new pause reason, `factory.toml` gains keys, and a new verb, a new result code and a new problem code join their closed lists.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" its Product-Owner Decisions; "C06b K-n" and "C06b obligation" are Wave 07 Cycle 06b's, "C06 obligation" Cycle 06's.
- "F-n" is a Baseline Fact below, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading and the planning experiments could not settle.
- Paths are relative to the repository root. Line numbers are at `db157c91` (the ticket branch after merging `origin/main` `c21a5394`); Task 0 checks them again.
- "The planning experiments" are the commands run on the planning machine on 2026-12-09 with bubblewrap 0.12.0 and pasta from nixpkgs `passt` 2026_07_16.090d739, NixOS 26.11, kernel 6.18.59; their transcript is in the planning session, and Task 6's design checkpoint repeats each as a test.

## Baseline Facts

F-1. **The host interface.** `src/factory/worker.rs`: `RunRequest { run, worker, identity, folders, ticket, primary, prompt }` (`:47-63`, `Clone, Debug`), `HarnessInvocation` (`:99-112`), `HarnessEnd { Exited(i32), Failed }` (`:114-121`), `trait Harness` (`:123-127`), `HostFailure { PrepareFailed, HarnessFailed, PackFailed, NotThisRun }` with `code()` (`:129-153`), `RunEnd { Exited(i32), Failed(HostFailure) }` (`:163-172`; `Exited` is "after the host packed the results out"), `trait WorkerRun { fn finished(&mut self) -> Option<RunEnd>; }` (`:174-179`; "Once there is an end, every asking answers the same one"), `trait WorkerHost { fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure>; fn pack_out(&mut self, run: &RunRequest) -> Result<(), HostFailure>; }` (`:181-188`). Nothing outside tests implements either (`:1-18`).

F-2. **The worker's side.** `prepare_worker` (`worker.rs:201`) removes `out/run`, empties `workers/<worker>` except the real folders `build` and `cache` (`KEPT`, `:41`; `empty_work`, `:353`), makes `workers/<worker>/repo` from `in/pack` through `odb.packwriter()` (`index_pack`, `:371`), sets the refs of `in/refs`, checks out the primary, opens `RepositoryService::open_at(workers/<worker>/data)`, sets the worker's identity in the clone's configuration, enables it with publication off, materializes the ticket's worktree and last writes `out/run`. `pack_worker` (`:278`) reads at most 64 bytes of `out/run` with `File::open` and answers `NotThisRun` unless it names the run, walks every local branch hiding the given refs, writes `out/pack` with libgit2's `PackBuilder::insert_walk` and `foreach` (`:313-334`), then `out/refs` (`:341`), each through `create_fresh` (`:391`: remove, then `create_new`). Neither reads the working directory or an environment variable: every path comes from the `RunRequest`. Both are library functions only: nothing in `src/bin` calls them.

F-3. **libgit2 always writes deltas.** git2 0.20.4's `PackBuilder` has no delta, window or depth setting (`packbuilder.rs:35-213`). libgit2 1.9.7 (`libgit2-sys =0.18.8`) fixes the window at 10 and the depth at 50 (`pack-objects.h:23-24`), takes as delta candidates objects of 50 bytes or more, and writes every delta as `REF_DELTA` naming its base by object ID (`pack-objects.c:341, 357-359, 1361`). Its indexer accepts `OFS_DELTA` and `REF_DELTA` and completes a thin pack from the object database (`indexer.c:1068`).

F-4. **The exchange.** `src/factory/exchange.rs`: `WorkerFolders { input, output, work }` (`:35-42`); `ExchangeBounds { ref_bytes, ref_lines, pack_bytes, pack_objects }` with defaults 1 MiB, 10,000, 1 GiB and 1,000,000 (`:47-68`); `ExchangeRefusal` (`:90`) with the codes `missing`, `not_regular`, `too_large`, `refs_malformed`, `pack_malformed`, `too_many_objects`, `pack_refused`, `object_missing` (`:113-122`); `read_returned(folders, bounds)` (`:367`) opens each file with `O_NOFOLLOW | O_NONBLOCK`, checks it by `fstat`, and checks the pack's length and 12-byte header (`:382`); `index_returned` (`:531`) streams the pack after its header into `odb.packwriter()` and commits it (`:567`), classing libgit2's `Os`, `NoMemory`, `Filesystem` and `Thread` errors as `Local` (a wait) and others as `PackRefused` (`indexer_failure`, `:593`). A refusal flags the ticket with rule `exchange` (`run/after.rs:433-450`). `prepare_folders` (`:218`, Unix; a refusing fallback at `:247`) makes the exchange and worker folders with mode 0700 and empties `in` and `out`.

F-5. **The run's request is built in `started`** (`src/factory/run.rs:1488`): the agent's definition comes from the repository's serving set (silently nothing when absent), the request at `:1517-1525` with an empty prompt, then `definition.prompt.render(&PromptValues { .. worktree: request.worktree().display().to_string(), .. })` (`:1532-1540`) and `env.host.start(&request)` (`:1543`). `request_of` (`src/factory/run/after.rs:46-56`) builds the same fields with an empty prompt for `pack_out`. `AgentDefinition { name, harness: String, model: Option<String>, may_set, take, prompt }` (`src/factory/agent.rs:20`); `harness` matches `^[a-z][a-z0-9-]{0,63}$` (`:241`), and nothing on the run path reads `harness` or `model`.

F-6. **The dispatcher and its host.** `Dispatcher::with_host(self, host: &'a mut dyn WorkerHost, publisher: &'a mut dyn Publisher)` (`src/factory/dispatcher.rs:1095`), whose publisher "serves its polls in place of the Polls given to new"; runs happen only when `hosted` (`:1157`: a host, a publisher and no dry run). Live runs are kept in memory (`live`, `:1042`); `wait` (`:1995`) asks each live run `finished()` once a second and ends the wait early when one has ended. A stop request or a first Ctrl-C with a run at `running` sets `draining` (`:2109`) and keeps ticking without looking at Ctrl-C until no run is at `running`. `ServicePolls` (`:61`) implements both `Polls` and `Publisher`, and takes the session's credentials by `&mut`; the tests pass a stand-in `Polls` to `new` and the real publisher to `with_host` (`run_tests.rs:859-865, 1135, 1178`).

F-7. **`factory run` in the CLI.** `answer_run` (`src/bin/manyhands-cli/dispatcher.rs:497`) refuses more than one of `--dry-run`, `--once` and `--until-idle`, answers `command_unavailable` for `--once` and `--until-idle` with "arrives with Cycle 06b." (`:526-536`), then checks the directory, `factory.toml`, the folders, the lock and the store, and calls `Dispatcher::new(&own, &store, options, Some(&held), &mut polls, &mut **sleep)` (`:596`) with no host. `factory_run` (`:617`) answers `platform_unsupported` off Linux first. The data of every answer before `started` is `factory_run` (`code`, `path`, `reason`, `problems`).

F-8. **`factory.toml`.** `src/factory/config.rs`, parsed with `toml_edit`: `FactoryConfig { operator, notify, poll_interval, repositories, agents }` (`:61`); the top-level keys `operator`, `notify`, `poll_interval_seconds`, `repository` and `agents`, any other an `unknown_key` problem (`:281-290`); `[agents.<agent>]` takes only `workers` (`agent`, `:547`). `ConfigProblemCode` has twenty codes in `ALL` (`:95-140`), pinned against the `factory_run`, `factory_setup` and `factory_status` schemas by `tests/read_contract.rs:859-878`. `CONFIG_TEMPLATE` (`:37-57`) is pinned byte for byte by `setup_tests.rs:478, 499` and `tests/cli/factory.rs:2336`, and `config_tests.rs:50` (`the_settings_parse`) checks that uncommenting it gives a valid file. `FactoryConfig` literals also appear in `dispatcher_tests.rs:516`, `choose_tests.rs:229` and `pause_tests.rs:32`.

F-9. **Pauses.** `PauseReason` (`src/factory/pause.rs:54`) has eleven reasons in `ALL` (`:69`), each `as_str`; `serving(&PauseInput)` (`:162`) decides them, per agent at `:252-272`; `PauseInput { config, repositories, sets, governance, waiting }` (`:129-138`) knows nothing of harnesses. `PauseReason::ALL` is pinned against `schemas/v1/factory_status.schema.json` (`paused.items.reason`) by `tests/read_contract.rs:900`, and `pause_tests.rs:274` (`skips_and_pauses`) is its table.

F-10. **Result codes and the verb catalog.** Every code is an entry of the `result_codes!` macro (`src/results.rs:527-560`), the factory's last (`PlatformUnsupported`, `FactoryRunning`, `:719-721`, both blocked, exit 3). The only exhaustive `match` over `ResultCode` outside the macro is `recovery()` (`src/repository/mutation/outcome.rs:789`; the factory codes at `:1011-1014`). A new code is pinned by `src/results_tests.rs` (`DESIGN_CODES`, 79, and the ordered messages), `tests/mutation_contract.rs` (`CODES_NO_FIXTURE_CAN_PRODUCE`, 6, `:1915`; `CODES_NO_MUTATION_GOLDEN_HAS`, 10, `:1985`), the `code` enums of `schemas/v1/envelope.schema.json` and `request.schema.json` (checked by `tests/read_contract.rs:1304, 1572`), both copies of the overview skill's `errors-and-exit-codes.md`, `docs/research/wave-03-api-audit.md` and the CLI contract (`:1173`). A new verb is a `CommandSpec` in `COMMANDS` (`src/bin/manyhands-cli/catalog.rs:43-51`; the factory's at `:1515-1560`) and an arm of `dispatch()` (`dispatch.rs:592`, the factory's at `:645-673`), and is pinned by `tests/cli/inventory.rs` (99 verbs at `:516`, the `NO_INPUT` and `DATA` lists), `catalog_tests.rs` (`DESIGN`, `:132-137`; the repo rule at `:182`), `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt`, `tests/cli/factory.rs:2261` (`factory_verbs_refuse_repo`), the contract's taxonomy and its count (`cli-contract.md:125, 218-221`), and, for a new output schema, `DATA_ROOTS` (92, `tests/mutation_contract.rs:1705`), `CLI_CASES` (`tests/support/cli.rs:236`) and `contract_enumerations()` (`tests/read_contract.rs:730`).

F-11. **No hidden verb.** `main` (`src/bin/manyhands-cli.rs:75-79`) parses every argument list with the clap tree built from `COMMANDS`; nothing bypasses the catalog, and no option is hidden.

F-12. **Child processes today.** The only production child is the notice command (`src/factory/notice.rs:157-216`): `env_clear()` then the eight names of `NOTICE_ENVIRONMENT` (`:22`), `try_wait` polled through the injected sleeper, `child.kill()` of the direct child after 30 s. Tests run a child by executing the test binary itself with `--exact <test>` and a marker variable the child test reads (`src/repository/local_sync/run_tests.rs:562-565, 632`; `src/factory/lock_tests.rs:58-66`, which also checks that the child reports "1 passed"). The crate has no `pre_exec`, `process_group`, `setsid` or `prctl` call. `libc` 0.2.189 is a direct dependency; `flate2` 1.1.10 and `sha1` 0.11.0 are in `Cargo.lock` only as transitive dependencies.

F-13. **Logs.** Nothing writes a run's log: `logs/` holds only `notices.log` (`dispatcher.rs:1948`, mode 0600). `factory setup` makes `logs/` with mode 0700 (`setup.rs:242`).

F-14. **The tools on the planning machine.** bubblewrap 0.12.0 is on `PATH` only through the Claude Code and Codex wrappers; neither `devenv.nix` (`:19-39`) nor the system profile provides it. pasta is in neither; nixpkgs has it as `passt`. `ip` (iproute2) is in the system profile. `.github/workflows/build.yml` installs neither tool on Linux (`:37-53`) and runs the tests at `:117`. Unprivileged user namespaces, nested ones included, work on the planning machine.

F-15. **What the planning experiments showed.** Each was run with `pasta --config-net --quiet` around `bwrap`:

1. With pasta's defaults, a TCP listener on the host's `127.0.0.1` is reachable inside at `127.0.0.1` (pasta forwards bound host ports, `-T auto`) and at the gateway address (pasta maps it to the host). With `-T none -U none` the first is closed; with `--no-map-gw` as well the second is closed. Outbound TCP and DNS still work.
2. pasta has no option that refuses a destination, so a link-local address such as `169.254.169.254` stays reachable. The command pasta runs is root in pasta's user namespace with `CAP_NET_ADMIN` over its network namespace, and `ip route add blackhole 169.254.0.0/16` there succeeds; a connection to `169.254.169.254` then fails at once. A `bwrap --unshare-user --uid <operator> --gid <operator> --cap-drop ALL` started after it runs as the operator's uid with no capabilities, and its `ip route del` of the blackhole answers "Operation not permitted". Without `--unshare-user --uid --cap-drop`, bwrap run as root in pasta's namespace keeps the capabilities and its child could delete the route.
3. `--dns-forward 198.18.0.53` with a sandbox `/etc/resolv.conf` of `nameserver 198.18.0.53` resolves names through the host's first nameserver, with the blackhole in place.
4. A SIGTERM sent to pasta, to the outer bwrap or to bwrap's process 1 does not reach the harness; a SIGTERM sent to the process group of bwrap's process 1 (the session `--new-session` makes) does, and the harness's handler runs. A SIGKILL to pasta ends every process of the sandbox. pasta exits with the status of the command it ran.
5. When the process that started pasta is killed, the sandbox keeps running, unless pasta was started with a parent-death signal of SIGKILL (`setpriv --pdeathsig KILL`), in which case nothing is left.
6. pasta closes descriptors it inherits beyond the standard three, so bwrap's `--info-fd` cannot pass through it; bwrap's process 1 is found as the child of pasta's child, by the parent links in `/proc`.

## Part A: The Tools, Devenv And CI (K-1, K-13)

`src/factory/sandbox.rs` gains `Tools { bwrap, pasta, ip }`, each an absolute path, and `Tools::find(path: &OsStr) -> Result<Tools, MissingTool>`, which takes the first executable regular file of each name in the given `PATH` value, in the order `bwrap`, `pasta`, `ip`, and names the first that is missing. `factory run` and `factory check` call it once with the dispatcher's own `PATH`. `start_check(&Tools, &WorkerProgram)` runs the `Probe { network: true }` sandbox (Part B), which has the harness's pasta, route and DNS, with the program's `probe` stage and no targets, waits for it with a 30-second limit through the injected sleeper, and answers whether it exited 0; it is what proves that user namespaces, pasta, the route and the program's mount work on this machine.

`devenv.nix`'s `packages` gain `bubblewrap`, `passt` and `iproute2` from the same `pkgs` (no new input, so `devenv.lock` does not change; Task 1 confirms), and `env.MANYHANDS_REQUIRE_SANDBOX = "1"`. The Build workflow's Linux step installs `bubblewrap passt iproute2` with the other packages, runs `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` when that key exists (Ubuntu 24.04 restricts unprivileged user namespaces through AppArmor; U-3), and sets `MANYHANDS_REQUIRE_SANDBOX: "1"` on the two test steps' environment.

`src/factory/sandbox_support.rs`, compiled under `cfg(test)`, gives `sandbox_or_skip(test: &str) -> Option<Tools>`: the tools found in the test process's `PATH` and a passing `start_check`, or else, when `MANYHANDS_REQUIRE_SANDBOX` is `1`, a panic naming what failed, and otherwise a line `skipped <test>: <reason>` on standard error and `None`. Every test that starts a real sandbox begins with it. No test sets an environment variable in its own process.

## Part B: The Sandbox Builder (K-2, K-3, K-4)

`src/factory/sandbox.rs` builds argument lists and environments; it starts nothing. Its tests compare lists, so they need no tools.

```rust
pub enum Shape { Prepare, Harness, Pack, Probe { network: bool } }

pub struct SandboxSpec<'a> {
    pub shape: Shape,
    pub tools: &'a Tools,
    pub program: &'a WorkerProgram,     // Part C
    pub folders: Option<&'a WorkerFolders>, // C06b's exchange and work folders; None for Probe
    pub read_only: &'a [PathBuf],       // factory.toml's sandbox_paths (Part F)
    pub resolv_conf: Option<&'a Path>,  // the Harness shape and a Probe with network only
    pub worktree: Option<&'a Path>,     // the Harness shape's working directory
    pub uid: u32,
    pub gid: u32,
    pub passed: &'a [(OsString, OsString)], // the allow-listed variables, as the dispatcher has them
}

pub fn command(spec: &SandboxSpec, inner: &[OsString]) -> (PathBuf, Vec<OsString>);
```

`command` answers the program to start and its arguments. For `Prepare`, `Pack` and `Probe { network: false }` it is bwrap with `--unshare-net`; for `Harness` and `Probe { network: true }` it is pasta, `--config-net --quiet -T none -U none --no-map-gw --dns-forward 198.18.0.53 --`, then the worker program's `net` stage (Part C) with the bwrap arguments after it. The bwrap arguments, in this order:

1. `--die-with-parent --new-session --unshare-user --uid <uid> --gid <gid> --cap-drop ALL --unshare-pid --unshare-ipc --unshare-uts --unshare-cgroup-try`, and `--unshare-net` when pasta is not around it.
2. `--clearenv`, then one `--setenv` for each variable of K-3, in the order K-3 lists them.
3. `--tmpfs /` is bwrap's default root; then `--ro-bind-try` of `/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64`, `/etc` and `/nix`; `--proc /proc`; `--dev /dev`; `--tmpfs /tmp`; `--tmpfs /run`; `--ro-bind-try /run/current-system /run/current-system`; `--dir /run/user/<uid>`; `--ro-bind <program> /run/manyhands/bin/manyhands-cli`; one `--ro-bind <path> <path>` for each `sandbox_paths` entry (not `-try`: a missing path makes bwrap exit non-zero, R-6).
4. By shape, each at the path it has outside: `Prepare`: `--bind <work>`, `--ro-bind <input>`, `--bind <output>`. `Harness`: `--bind <work>` only, and `--ro-bind <resolv_conf> /etc/resolv.conf`. `Pack`: `--ro-bind <work>`, `--ro-bind <input>`, `--bind <output>`. `Probe`: no folder of a worker; `--tmpfs /run/manyhands/work` with `--dir /run/manyhands/work/home`, which `HOME` names, and, with network, the resolv.conf. `factory check` and the start check write that resolv.conf to a temporary file outside the factory directory and remove it after.
5. `--chdir`: the ticket's worktree for `Harness`, `<work>` otherwise.
6. `--`, then `inner`.

Nothing else is mounted: not the operator's home (the worker's folders under it appear only as the paths bwrap makes for those binds), not the factory directory, its `store.sqlite3`, `data/`, `clones/`, `logins/` or `logs/`, not another worker's folders, and no exchange folder in the `Harness` shape, so the harness cannot write `exchange/<worker>/out/run` (C06b obligation) nor any file the dispatcher reads.

`WorkerFolders` comes from C06b's `prepare_folders`, so every bind is a folder the dispatcher made with mode 0700 and checked is no link. The `Harness` shape's resolv.conf is `exchange/<worker>/resolv.conf`, written by the host with mode 0600 before it starts the harness; `exchange/<worker>/` itself is never mounted.

The `net` stage (Part C) runs in pasta's namespaces with pasta's root, outside bwrap: it runs `<ip> route add blackhole 169.254.0.0/16`, and only when that exits 0 replaces itself with bwrap (`CommandExt::exec`), so the harness never starts on a network without the route (decision 8). IPv6 link-local addresses are U-2.

**K-3's variables.** Passed from the dispatcher's own environment when set: `PATH` (with `/run/manyhands/bin:` put first), `LANG`, `LANGUAGE`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES`, `TZ`, `TZDIR`, `LOCALE_ARCHIVE`, `SSL_CERT_FILE`, `NIX_SSL_CERT_FILE`, `NIX_REMOTE`, `NIX_PATH`, `USER` and `LOGNAME`. Set (for `Probe`, `<work>` is `/run/manyhands/work`): `HOME=<work>/home`, `TMPDIR=/tmp`, `XDG_RUNTIME_DIR=/run/user/<uid>`, `MANYHANDS_DATA_DIR=<work>/data`, `CARGO_HOME=<work>/cache/cargo`, `CARGO_TARGET_DIR=<work>/build/cargo`, `XDG_CACHE_HOME=<work>/cache/xdg`, `npm_config_cache=<work>/cache/npm` and `NO_COLOR=1`. Every other variable is absent, `SSH_AUTH_SOCK`, `MANYHANDS_FACTORY_DIR` (C06 obligation), `DBUS_SESSION_BUS_ADDRESS`, `DISPLAY`, `WAYLAND_DISPLAY`, `GH_TOKEN` and `GITHUB_TOKEN` among them. The list is one `const` in `sandbox.rs`, and `factory check` reads the same list.

## Part C: The Worker's Side In The Sandbox (K-5, K-6)

**The internal stage.** `main` in `src/bin/manyhands-cli.rs` checks, before `parse::parse`, whether its first argument is exactly `--factory-worker`; if so it calls `manyhands::factory::run_stage(<second argument>, stdin, stdout)` and exits with its status. Nothing is added to the catalog, help, the inventory or the contract's taxonomy (R-1). `run_stage` lives in a new `src/factory/stage.rs`, compiled on every platform, answering status 2 for every stage off Linux:

| Stage | Reads | Does | Exit |
| --- | --- | --- | --- |
| `prepare` | a `WorkerRequest` (below) as one JSON object on stdin | K-6's removal, then `prepare_worker` | 0, or 1 |
| `pack` | a `WorkerRequest` | `pack_worker` | 0, 3 for `NotThisRun`, or 1 |
| `probe` | a `ProbeTargets` (Part G) | Part G's probes | 0 with a `ProbeReport` as one JSON object on stdout, or 1 |
| `net` | the arguments after the stage: `<ip> -- <bwrap> <bwrap arguments>` | runs `<ip> route add blackhole 169.254.0.0/16`, then executes bwrap | bwrap's, or 1 when the route fails |

`WorkerRequest` is a private serde struct holding every `RunRequest` field as text or a number, built by `From<&RunRequest>` and turned back with `TryFrom`; a malformed object exits 1. A stage writes nothing to stdout but the probe's report and nothing to stderr but one line naming its failure, which the host copies into the run's log (Part D).

**The worker program.** `WorkerProgram { path: PathBuf, prefix: Vec<OsString>, stage: StageSelector, extra: Vec<(OsString, OsString)> }`, where `StageSelector` is `Argument` in production (the program is `std::env::current_exe()`, the prefix `["--factory-worker"]` and the stage its next argument) and, under `cfg(test)` only, `Variable(name)`: the program is the test binary, the prefix `--exact <child test> --nocapture`, the stage passed in the named variable, and `extra` set into the sandbox with `--setenv` after K-3's list (R-11). Inside the sandbox the program is always `/run/manyhands/bin/manyhands-cli`.

**K-6, before each run.** In the `prepare` stage, before `prepare_worker`, remove from `<work>/cache/cargo` the entries `config`, `config.toml`, `credentials` and `credentials.toml`, and from `<work>/cache/npm` the entry `.npmrc`, whatever each is (a link is removed as a link, a folder with its contents), ignoring one that is missing (decision 5). `prepare_worker` then empties the rest of `<work>` except `build` and `cache` as today, and makes `<work>/home` empty. `<work>/build/cargo` and `<work>/cache/{cargo,xdg,npm}` are made when missing.

## Part D: The Host (K-7, K-10)

`src/factory/host.rs` (Linux; the type compiles everywhere and its `start` answers `HarnessFailed` off Linux, R-28 of Cycle 06b):

```rust
pub struct SandboxSettings {
    pub directory: PathBuf,              // the factory directory
    pub tools: Tools,
    pub program: WorkerProgram,
    pub harnesses: BTreeMap<String, HarnessSpec>,   // Part F
    pub read_only: Vec<PathBuf>,
    pub uid: u32, pub gid: u32,
    pub passed: Vec<(OsString, OsString)>,
    pub clock: Arc<dyn Clock>,            // the dispatcher's injected clock (DispatcherOptions::clock, `src/factory/dispatcher.rs:409`; the trait is `src/repository/mutation/mod.rs:395`)
}

pub struct SandboxHost { settings: SandboxSettings, live: Rc<RefCell<BTreeMap<String, Live>>> }
impl WorkerHost for SandboxHost { .. }
struct SandboxRun { worker: String, run: i64, state: Rc<RefCell<BTreeMap<String, Live>>> }
impl WorkerRun for SandboxRun { .. }
```

**Starting a child.** Every sandbox is started by one function, `spawn(command, stdin, stdout, stderr)`, which sets `CommandExt::process_group(0)`, so the terminal's Ctrl-C never reaches a sandbox, and in one `pre_exec` closure calls `libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL)` and then checks `libc::getppid()` against the dispatcher's process ID, exiting at once if the parent is already gone. This is the crate's one `unsafe` block (R-2). Children are started only from `start`, `finished` and `pack_out`, which the dispatcher calls on its own thread (C06b's tick and `wait`), so the parent-death signal follows the process (U-4).

**The stages of a run.** `start(request)`: refuse with `HarnessFailed` when `request.harness` names no harness of the settings (Part F's pause keeps that from happening); otherwise spawn the `prepare` sandbox with the request on stdin, record `Live { run, stage: Preparing, child, ended: None, term_at: None, kill_at: None }` for the worker, and return a `SandboxRun`. Nothing blocks. `finished()` advances the worker's `Live` by `try_wait`:

| Stage | The child | Next |
| --- | --- | --- |
| Preparing | exits 0 | write `exchange/<worker>/resolv.conf`, open the run's log, spawn the harness (`Harness` shape with the expanded command of Part F), stage Running |
| Preparing | exits non-zero or is signalled | end `Failed(PrepareFailed)` |
| Running | exits with status `s` | spawn the `pack` sandbox, stage Packing, keep `s` |
| Running | is signalled (`end`, or anything else), or the spawn failed | end `Failed(HarnessFailed)` |
| Packing | exits 0 | end `Exited(s)` |
| Packing | exits 3 | end `Failed(NotThisRun)` |
| Packing | other | end `Failed(PackFailed)` |

Once ended, `finished()` answers the same end for ever and the `Live` keeps no child. A child is always reaped by `try_wait` or `wait`.

**Ending a run.** `SandboxRun::end(grace)` (Cycle 06c's trait method, R-3): while Preparing or Packing, SIGKILL the child at once; while Running, send SIGTERM to the process group of bwrap's process 1 (found from pasta's child by the parent links of `/proc/<pid>/stat`, F-15 6), set `kill_at = now + grace` from the settings' clock, and at the first `finished()` at or after `kill_at` with the child still there, SIGKILL pasta, which ends every process of the sandbox (F-15 4). The run then ends as the table says. A second `end` changes nothing.

**`pack_out(request)`.** When the worker has a live child, SIGKILL it and `wait` for it first (C06b obligation: a `pack_out` after the dispatcher stopped first ends any harness still running). Then spawn the `pack` sandbox and `wait` for it: 0 is `Ok(())`, 3 `NotThisRun`, other `PackFailed`. It blocks, as C06b's interface has it.

**What outlives a run.** Nothing: the parent-death signal ends a sandbox whose dispatcher dies, by any signal; bwrap's `--die-with-parent` and `--unshare-pid` end every process inside with bwrap; and a run reports its end only after its `pack` child has exited, so no process on the worker's side runs while the dispatcher reads or empties the exchange. That meets C06b's second obligation without fd-relative traversal (R-4).

**The run's log** (K-10). `logs/run-<run>.log`, opened by the host with `O_NOFOLLOW`, `O_CREAT`, `O_APPEND` and mode 0600 when the harness is spawned, as its stdout and stderr. The `prepare` and `pack` children's stderr goes to the same file: the host opens it already at `prepare`, so the file holds, in order, any failure line of `prepare`, the harness's output as it wrote it, and any failure line of `pack`. Nothing bounds, rotates or removes a log (Known Limits). The stdin of the harness is `/dev/null`.

## Part E: The Returned Pack (K-8)

`src/factory/pack.rs`, compiled everywhere:

- `objects_to_return(clone: &Repository, tips: &[Oid], given: &[Oid]) -> Result<Vec<Oid>, git2::Error>`: the commits a revwalk from `tips` reaches with every `given` hidden, in the walk's order, each followed by the trees and blobs of its tree that are not among the trees and blobs of the given commits' trees (every given commit's whole tree is read once into a set; a subtree whose ID is in the set is skipped with everything under it), each object once. Gitlinks (submodule entries) are skipped. Annotated tags are never returned: the worker's side lists branches only.
- `write_pack(clone: &Repository, objects: &[Oid], out: impl Write) -> Result<(), PackError>`: a version 2 pack with one whole-object entry for each object, in the given order (type and inflated size in the entry header, then the object's content deflated with `flate2`'s zlib encoder at its default level), and the SHA-1 of everything before it as the trailer, from `sha1` (decision 9).
- `scan_pack(file: &mut File, length: u64, header: &[u8; 12], bounds: &ExchangeBounds) -> Result<(), ExchangeRefusal>`: reads from offset 12 through a buffered reader, and for each of the header's count of entries reads the type and size header (at most 10 bytes; longer is `pack_malformed`), refuses types 6 and 7 with `pack_delta` and any type other than 1 to 4 with `pack_malformed`, refuses a declared size over `bounds.object_bytes` with `object_too_large`, inflates the entry with `flate2::Decompress` while counting its output, refusing output beyond the declared size or a stream that ends short of it or fails with `pack_malformed`, and adds the size to a running total, refusing a total over `bounds.inflated_bytes` with `inflated_too_large`. After the last entry exactly 20 bytes must remain before `length`; otherwise `pack_malformed`. It checks no checksum (the indexer does). It reads each byte of the pack once and holds at most one buffer of input and one of output.

`pack_worker` (F-2) writes `out/pack` with `objects_to_return` and `write_pack` in place of `PackBuilder`, and `out/refs` as today. `read_returned` (F-4) calls `scan_pack` after the header's checks and before it returns, so a refusal is a reading's refusal, flagged as C06b's are. `ExchangeBounds` gains `object_bytes` (512 MiB) and `inflated_bytes` (4 GiB) (R-5). `ExchangeRefusal` gains `PackDelta` (`pack_delta`), `ObjectTooLarge` (`object_too_large`) and `InflatedTooLarge` (`inflated_too_large`), eleven in all. `flate2` (with its default `miniz_oxide` backend, `default-features` as `Cargo.lock` has them) and `sha1` become direct dependencies at the versions `Cargo.lock` holds.

## Part F: `factory.toml`, The Run Request And The Pause (K-9)

`config.rs` gains, in `FactoryConfig`, `harnesses: Vec<HarnessSpec>` (in file order) and `sandbox_paths: Vec<PathBuf>`, parsed from:

```toml
## Extra read-only paths the sandbox mounts, at the same path inside.
# sandbox_paths = ["/opt/toolchains"]

## A harness of your own: the command, with {prompt} and {worktree}; and,
## optionally, the arguments that name the model, put after the program.
# [harness.my-tool]
# command = ["my-tool", "run", "--dir", "{worktree}", "{prompt}"]
# model_args = ["--model", "{model}"]
```

`HarnessSpec { name, command: Vec<String>, model_args: Vec<String> }`. Problems, each with its key as `harness.<name>[.<key>]` or `sandbox_paths`: a harness name that does not match the agent definitions' pattern is `invalid_name`; a `harness` that is not a table of tables, or a `command` or `model_args` that is not an array of strings, is `wrong_type`; a missing `command` is `missing_key`; an empty `command` is `empty_list`; an argument that is empty or holds a control character, a `{...}` other than `{prompt}` and `{worktree}` in `command` or other than `{model}` in `model_args`, or a `command` with no argument holding `{prompt}`, is `invalid_command`; another key in a harness's table is `unknown_key`. A `sandbox_paths` that is not an array of strings is `wrong_type`; an entry that is not absolute, holds a `.` or `..` component or a control character, or is the factory directory, inside it or holds it, is the new `invalid_sandbox_path`, the twenty-first `ConfigProblemCode`. The template gains the lines above, commented.

**Expansion.** `HarnessSpec::expand(&self, prompt: &str, worktree: &Path, model: Option<&str>) -> Vec<String>`: the command with `{prompt}` and `{worktree}` replaced in every argument (an argument may hold other text around them), and, when the agent has a model and the harness has `model_args`, the model arguments with `{model}` replaced put right after the first element. An agent with a model and a harness without `model_args` runs without it (R-7). The expansion never goes through a shell.

**The run request.** `RunRequest` gains `harness: String` and `model: Option<String>`, filled in `started` (F-5) from the agent's definition and in `request_of` from the same definition when it is still defined (empty and `None` otherwise: `pack_out` reads neither).

**The pause** (decision 7). `PauseInput` gains `harnesses: &'a BTreeSet<String>`, the names the host can run (in this Cycle, `factory.toml`'s harnesses). `serving` pauses an agent whose definition's `harness` is not among them with the new `PauseReason::HarnessUnavailable` (`harness_unavailable`, the twelfth), checked after the agent's own definition reasons (`agent_invalid`, `agent_waiting`, `agent_hidden`), so a definition that cannot be read is reported as such. The pause is an ordinary pause: its events, its notice subject `pause:<agent>:<repository>`, `factory status`'s `paused` and a run whose agent is paused waiting at `returned` (C06b) are unchanged. `--dry-run` shows it.

## Part G: `factory check` (K-11)

`src/factory/check.rs`:

```rust
pub struct CheckReport { pub ready: bool, pub checks: Vec<Check> }
pub struct Check { pub name: &'static str, pub state: CheckState, pub reason: Option<String> }
pub enum CheckState { Ok, Failed, Missing, Skipped }   // "ok", "failed", "missing", "skipped"
pub fn check(input: &CheckInput) -> CheckReport;
```

The checks, in order, each `Skipped` once an earlier one in its chain has not passed: `bwrap`, `pasta`, `ip` (found: `Missing` otherwise); `sandbox` (a `Probe { network: false }` sandbox runs the `probe` stage with no targets); `network` (`Probe { network: true }`, with pasta and the route, does the same); then, from one `probe` run in `Probe { network: true }` with `ProbeTargets` the check builds, `home` (`HOME` is an empty folder), `keys` (none of: the operator's `~/.ssh`, the operator's Manyhands data directory, the factory directory, its `data/`, `logins/` and `store.sqlite3` exists inside), `agent` (`SSH_AUTH_SOCK` is unset, and the host's agent socket path, when the dispatcher has one, does not exist inside), `variables` (none of K-3's absent names is set), `sockets` (a connection to an abstract Unix socket the check listens on outside is refused, and `/run/user/<uid>/bus` and `/tmp/.X11-unix` do not exist inside), `loopback` (a TCP connection to a listener the check opens on the host's `127.0.0.1`, tried inside at `127.0.0.1` and at the namespace's default gateway, both fail within one second), `link_local` (a TCP connection to `169.254.169.254:80` fails at once with a routing error) and `sandbox_paths` (each exists inside). `ready` is true when every check is `Ok`.

`ProbeTargets` and `ProbeReport` are serde structs: the targets list paths that must not exist, names that must be unset, an abstract socket name, a TCP port, and paths that must exist; the report gives each target's outcome. The probe's logic is plain library code (`stage::probe(targets) -> ProbeReport`), so a test runs it outside any sandbox, where it must report the host's listener reachable and the paths present: the test that shows every probe can fail (Testing).

**The verb.** `factory check`: a read, `Availability::Available("C5")` as the other factory verbs, refusing `--repo`, with no options. It answers `platform_unsupported` off Linux, `invalid_path` when no factory directory can be determined, `invalid_configuration` (with `factory_run`'s data, as `factory run` gives it) for a `factory.toml` with problems, and otherwise `ok` with data `factory_check`: `ready` and `checks` (`name`, `state`, `reason`). It needs no `factory setup` and creates nothing: a directory that does not exist is checked as one that does (its paths simply do not exist inside). Human output prints one line per check, as `factory status` prints its facts. Cycle 07b adds its harness, login, definition and key checks after these.

## Part H: `factory run` Given Its Host (K-12)

In `answer_run` (F-7), when not `--dry-run`, after the checks of the directory and its folders and before the lock: `Tools::find` and `start_check`; a missing tool answers the new code `sandbox_unavailable` with `factory_run`'s data (`code`, `path` null, `reason` "bwrap is not installed." or the like, `problems` empty), as does a failing start check ("A sandbox could not start on this machine."). Then the dispatcher is built as `Dispatcher::new(.., &mut Unused, ..).with_host(&mut host, &mut polls)`, where `Unused` is a `Polls` in `dispatcher.rs` (`Polls::poll(&mut self, root, request) -> ResultCode`, `:54-56`) that is never called when there is a publisher (R-8); `--dry-run` keeps today's `Dispatcher::new(.., &mut polls, ..)` with no host. The host is a `SandboxHost` over the factory directory, the tools, `current_exe()`, `factory.toml`'s harnesses and sandbox paths, the process's uid and gid, K-3's passed variables from the process environment and the system clock.

**`sandbox_unavailable`**: a new `ResultCode`, after `FactoryRunning`, blocked (exit 3), message "The sandbox's tools are missing or cannot start.", no recovery (an arm beside `PlatformUnsupported` in `outcome.rs`'s `recovery`).

**`--once` and `--until-idle`.** If Cycle 06c has merged by Task 8, the flags are wired to its library loop as its documents say and no longer answer `command_unavailable`; if not, they stay as they are and the obligation passes to whichever of Cycles 06c and 07 merges second (agreed with Cycle 06c's planning on 2026-12-09).

## Testing

Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows in `tests/cli/factory.rs`. Tests that start a real sandbox begin with `sandbox_or_skip` (Part A). Fixtures:

- **The worker program in tests** (R-11): the test binary, with `--exact factory::stage_tests::worker_child --nocapture` and the stage in `MANYHANDS_TEST_WORKER_STAGE`; `worker_child` returns at once unless that variable is set, and otherwise calls `run_stage` with the process's stdin and stdout and exits with its status. The test binary is also mounted read-only at its own path, through the settings' `read_only`, so a scripted harness can run it.
- **The scripted harness**: a `HarnessSpec` whose command is the test binary with `--exact factory::host_tests::harness_child --nocapture` and a marker variable naming a script; `harness_child` reads the script from the variable and does it in its working directory (commit a file, write to stdout, sleep until signalled, exit with a status, try to write `exchange/<worker>/out/run`).
- **C06b's factory world** (`end_to_end_tests.rs`, `RemoteWorld`), with the `SandboxHost` in place of `TestHost`, for one end-to-end row.

Clocks: the host's grace and the start check's limit go through the injected clock and sleeper; the only real time is the children's own running, bounded by each test's script. No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; no test sets an environment variable in its own process; the CLI rows set `PATH` only in the child's environment.

The tables, each written first and red against a stub:

| Test | What | Tools |
| --- | --- | --- |
| `factory::sandbox_tests::the_arguments` | each shape's full bwrap and pasta argument list, from a fixed spec | none |
| `factory::sandbox_tests::the_environment` | K-3: passed, set and absent names, `PATH` first entry | none |
| `factory::sandbox_tests::tools_are_found_in_order` | `Tools::find` over a temporary `PATH` | none |
| `factory::config_tests::harnesses_and_sandbox_paths` | every problem of Part F, and a valid file | none |
| `factory::config_tests::harness_commands_expand` | Part F's expansion, with and without a model | none |
| `factory::pack_tests::returned_objects` | `objects_to_return` over local repositories: a new file, a changed subtree skipped, a restored old blob, a second branch, a gitlink | none |
| `factory::pack_tests::the_scan` | `write_pack` passes the scan and indexes; a `REF_DELTA` (from libgit2's builder) and an `OFS_DELTA` (hand-built) entry, a declared size over the bound, a total over the bound, a short or overlong zlib stream, an unknown type, a long size header and trailing bytes each refuse with their code | none |
| `factory::stage_tests::the_cache_configuration_is_removed` | K-6's five entries as a file, a link and a folder, and a missing one | none |
| `factory::stage_tests::the_probe_sees_the_host` | the probe outside any sandbox reports the listener reachable and the paths present | none |
| `factory::host_tests::a_run_and_its_stages` | prepare, harness and pack in real sandboxes: exit statuses, each failure's end, `NotThisRun`, the log's content, the harness unable to write `out/run` | real |
| `factory::host_tests::nothing_outlives_a_run` | `end` with SIGTERM caught and ignored (killed after the grace), `pack_out` ending a live harness, and a parent killed while its sandbox runs (a re-executed test child starts a sandbox and is killed) | real |
| `factory::check_tests::the_sandbox_hides_the_host` | every check `Ok` on a machine with the tools | real |
| `factory::end_to_end_tests::a_sandboxed_run_publishes` | C06b's world with the sandbox host: a scripted harness commits, the run is checked and published | real |
| `factory::pause_tests::skips_and_pauses` | a new row: an agent whose harness is unknown (E-8) | none |
| `tests/cli/factory.rs` | `factory check` refuses `--repo`, answers `invalid_path` with no directory and its golden with `PATH` holding no tool; `factory run` answers `sandbox_unavailable` with `PATH` holding no tool | none |

## Named Edits To Pre-Existing Tests

- E-1. `tests/cli/inventory.rs`: the verb count 99 becomes 100 (`:516`); `factory check` joins `NO_INPUT` and `DATA`.
- E-2. `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt` gain `factory check`.
- E-3. `src/bin/manyhands-cli/catalog_tests.rs`: `DESIGN` (`:132-137`) and the repo rule's `matches!` (`:182`) gain `factory check`.
- E-4. `tests/cli/factory.rs::factory_verbs_refuse_repo` (`:2261`) loops over `check` too.
- E-5. `src/results_tests.rs`: `DESIGN_CODES` gains `sandbox_unavailable` (80), and the ordered messages its message.
- E-6. `tests/mutation_contract.rs`: `CODES_NO_MUTATION_GOLDEN_HAS` gains `sandbox_unavailable` with the reason "a refusal of `factory run`, not a mutation" (11); `DATA_ROOTS` gains `factory_check` (93); `tests/support/cli.rs`'s `CLI_CASES` gains the `factory check` golden's case.
- E-7. `tests/read_contract.rs`: `contract_enumerations()` gains `factory_check`'s `state` enum, and its count (`:2044`) grows by one.
- E-8. `src/factory/pause_tests.rs::skips_and_pauses` (`:274`) gains a row; every `PauseInput` literal (in `pause_tests.rs`, `dispatcher_tests.rs` and `choose_tests.rs`) gains `harnesses`.
- E-9. `FactoryConfig` literals (`config_tests.rs:50`, `dispatcher_tests.rs:516`, `choose_tests.rs:229`, `pause_tests.rs:32`) gain `harnesses: vec![]` and `sandbox_paths: vec![]`; `the_settings_parse`'s template checks hold with the new commented lines (uncommented, they parse).
- E-10. `src/factory/exchange_tests.rs`: `pack_of` (`:46`) and `src/factory/run_tests.rs::loses_the_tree` (`:3637`) write their packs with `pack::write_pack` in place of libgit2's builder, keeping the objects they hold, since a pack with deltas is now refused; `the_reading_refuses`'s table (`refusal_rows`, `:250`) gains a row for each new code.
- E-11. Every `RunRequest` literal in tests (`worker_tests.rs`'s `Dispatch::request` and any other Task 0 finds) gains `harness` and `model`.

Each only adds this Cycle's names, fields or rows to what a test pins or builds, except E-10's change of a fixture's pack writer, which keeps every assertion. Task 0 confirms them by reading the tests; any other pre-existing test that fails is logged as E-12 onward and waits for the owner.

## Document Amendments

- D-1. RFC "Workers": an amendment dated by this Cycle, saying what the code does: the three shapes and their mounts and variables, pasta's options, the blackhole route and `ip`, the resolv.conf, the identity and capabilities inside, the internal stage, the host's stages and ends, ending a run, the parent-death signal, the caches and the removed configuration files, the custom harness and `sandbox_paths`, and the run's log.
- D-2. RFC "The factory directory": `factory.toml`'s `harness` tables and `sandbox_paths`, and `invalid_sandbox_path`.
- D-3. RFC "The dispatcher" (Cycle 06b's amendment): the returned pack holds no deltas, the scan and its three codes and two bounds, Cycle 05's obligation 9 met.
- D-4. CLI contract: `factory check` in the taxonomy and the counts (100 verbs, 52 mutating, 28 input-taking); `factory run`'s new refusal in its order and that it starts workers; `sandbox_unavailable` in the codes; `harness_unavailable` among `factory status`'s reasons; the internal `--factory-worker` entry described as internal, Linux only and outside the contract's stability.
- D-5. The overview skill's `errors-and-exit-codes.md` (both copies) and `docs/research/wave-03-api-audit.md`: `sandbox_unavailable`.

## Rulings

Each with what it costs if wrong.

- R-1. **The worker's side is an internal entry of `manyhands-cli`**, checked before clap, not a catalog verb and not a second binary. A second binary would change `Cargo.toml`'s bins, the release's binary list and the Homebrew tap; a catalog verb would show in help and the inventory. Cost: a person can type `manyhands-cli --factory-worker prepare`; it reads stdin and does what a stage does, with nothing a person could not do with the library.
- R-2. **One `unsafe` block**, the `pre_exec` that sets the parent-death signal (F-15 5). `process_group(0)` is safe. Cost: the closure runs between `fork` and `exec`, so it calls only `prctl`, `getppid` and `_exit`, which are async-signal-safe.
- R-3. **`end` is Cycle 06c's trait method.** This Cycle implements it on `SandboxRun` as an inherent method with 06c's signature (`fn end(&mut self, grace: Duration)`), used by `pack_out`'s path and its tests; whichever of 06c and 07 merges second makes it the trait's. Cost: a merge of one signature.
- R-4. **No fd-relative traversal of the exchange.** C06b's second obligation asks for it only if a process on the worker's side can write `exchange/<worker>/` or outlive its run; the harness has no exchange mount, `prepare` and `pack` are this program's code, and nothing outlives a run (Part D). Cost: a flaw in that argument leaves C06b's Known Limit as it is.
- R-5. **The bounds**: 512 MiB for one object and 4 GiB in all, inflated. Cost: a run that commits a larger generated file is flagged `object_too_large` or `inflated_too_large`; the operator clears it, and the bounds are constants a later change can raise.
- R-6. **A missing `sandbox_paths` entry fails the sandbox** (`--ro-bind`, not `--ro-bind-try`): the run ends `prepare_failed`, and `factory check` reports it. Cost: a run fails where it might have succeeded without the path.
- R-7. **A model with no `model_args` is ignored**, not a pause. Cost: an agent runs a custom harness on its default model.
- R-8. **`Unused` polls.** With a host, the dispatcher polls through its publisher (F-6), so the `Polls` given to `new` is never called; `Unused` answers `internal_error` and has a `debug_assert!` that it is not called. Cost: none unless the dispatcher's polling changes.
- R-9. **The pack's object set is read from the given commits' trees, not their history**, so a blob a run restores from an older commit is sent again. Cost: a larger pack in that case; nothing the dispatcher lacks is ever left out.
- R-10. **The DNS forwarding address is `198.18.0.53`**, in the range RFC 2544 reserves for benchmarking, outside link-local and private ranges a host's own network is likely to use. Cost: a host whose network routes 198.18.0.0/15 cannot reach that one address from a sandbox.
- R-11. **Tests run the worker program as the test binary** with a stage variable, as `local_sync`'s child tests do, because a library test cannot find `manyhands-cli`. Cost: the CLI's `--factory-worker` branch is covered by the CLI rows and the final review only.
- R-12. **`factory run` checks the tools before the lock**, so a machine without them refuses before taking it. Cost: none.
- R-13. **`factory check` answers `ok` with its findings as data**, as `factory status` does. Cost: a script must read `ready`.

## Unverified

- U-1. **A symbolic link at `/etc/resolv.conf`** (as systemd-resolved makes): binding a file onto it inside a read-only `/etc` was not tried. Task 6's design checkpoint tries it with a link in a temporary root; if bwrap cannot, the `Harness` shape binds `/etc`'s entries one by one except `resolv.conf`.
- U-2. **IPv6 link-local addresses**: whether pasta carries a connection to an `fe80::/10` address out of the host was not tried. Task 6 tries one; if it does, the `net` stage also adds `ip -6 route add unreachable fe80::/10`, after checking that the namespace's own routes still work.
- U-3. **Ubuntu 24.04's runners**: that `kernel.apparmor_restrict_unprivileged_userns=0` lets bwrap start there is from Ubuntu's documentation, not a run; native CI runs after merge (AGENTS.md), and a failure there is follow-on work.
- U-4. **The parent-death signal fires when the thread that started the child ends.** The dispatcher starts children only on its one thread (F-6), so it ends only with the process; Task 6 checks that no child is started on another.

## Design Checkpoint Obligations

Task 6 (the host) starts with its two tables red against a stub, then repeats each of F-15's experiments as a row, and settles U-1, U-2 and U-4. Its findings are recorded in the ledger; a finding that changes K-2 to K-7 stops for the owner.

## Alternatives Rejected

- **pasta attached to bwrap's network namespace** (`bwrap --unshare-net --block-fd` and `pasta <pid>`): more moving parts, and bwrap's descriptors would still not pass through a parent pasta (F-15 6).
- **`--as-pid-1`**: the harness would be the namespace's process 1, which ignores signals it has no handler for, so SIGTERM would not end a harness that does not catch it.
- **A pack scanner that allows deltas**: it would have to hash every object to find a `REF_DELTA`'s base and its depth (decision 2).
- **`setpriv --pdeathsig`** as a fourth tool, in place of `pre_exec`.
- **Netlink code for the route** (decision 8).

## Risks

- **A harness that misbehaves inside the sandbox** reaches the network and the worker's own folders, as the RFC accepts; the guard is the boundary.
- **Tools differ across distributions.** The mount list takes each system folder only if it exists, and `sandbox_paths` adds what a machine needs; `factory check` says what is missing.
- **A test machine without the tools** skips the real-sandbox tests unless `MANYHANDS_REQUIRE_SANDBOX` is set; Devenv and CI set it (decision 4).

## Amendments In Execution

None yet.
