---
id: 01M9EHD0FNDB2AXT0BD8F6Q0FY
title: 'Wave 07 Cycle 07 Design: Workers In A Sandbox'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07 Design: Workers In A Sandbox

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`). Cycle document: [Cycle 07](../Cycles/wave-07-cycle-07-workers-sandbox.md). Plan: [Cycle 07 implementation plan](2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

Status: **approved**, 2026-12-10 (decision 21): revision 5 (Cycle document `aadcf86b`, design `557fde5d`, plan `c89ff6e9`), with the approval's edits in revision 6. Revisions 1 to 3 had independent reviews and revision 4 a focused check; revisions 5 and 6 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 6a and 6b and the final review. Implementation: authorized, 2026-12-10 (decision 22). Named edits E-1 to E-12 are approved, and in advance any edit that only adds this Cycle's names, fields or rows to what a test pins; any other edit to an existing test stops for the owner. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-15 are built: a sandbox builder, the worker's side run as internal stages of `manyhands-cli`, a worker host behind Cycle 06b's `WorkerHost`, a pack format with no deltas and its scan, the new `factory.toml` keys, `factory check`, and `factory run` given its host. The Cycle document governs where the two differ. K-7 and K-8, the host's process handling, are stated in the Cycle document as tables of required outcomes; this design gives the mechanism Tasks 6a and 6b start from, and those tasks are test-first, with a design checkpoint that may change the mechanism but not an outcome.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" its Product-Owner Decisions; "C06b K-n" and "C06b obligation" are Wave 07 Cycle 06b's, "C06 obligation" Cycle 06's, "C06c obligation n" those Cycle 06c recorded on this ticket on 2026-12-10.
- "F-n" is a Baseline Fact, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading and the experiments could not settle.
- Paths are relative to the repository root. Line numbers are at `db157c91`; Task 0 checks them again.
- "Counts at the merge": a count this Cycle changes (verbs, result codes, problem codes, pause reasons, schema data roots, refusal codes) grows by what this Cycle adds to main as it is at the merge; if Cycle 06c merges first, the next merge recomputes each.
- "The experiments" are the commands run on the planning machine on 2026-12-09 and 2026-12-10 with bubblewrap 0.12.0 and pasta (`passt` 2026_07_16.090d739), NixOS 26.11, kernel 6.18.59, by the planner and the reviewers (transcripts in the planning session's scratch: `review1-*.md`, `review2-*.md`).

## Baseline Facts

F-1. **The host interface.** `src/factory/worker.rs`: `RunRequest { run, worker, identity, folders, ticket, primary, prompt }` (`:47-63`), `HarnessInvocation`, `HarnessEnd` and `trait Harness` (`:99-127`), `HostFailure { PrepareFailed, HarnessFailed, PackFailed, NotThisRun }` (`:129-153`), `RunEnd { Exited(i32), Failed(HostFailure) }` (`:163-172`), `trait WorkerRun { fn finished(&mut self) -> Option<RunEnd>; }` (`:174-179`; "every asking answers the same one"), `trait WorkerHost { fn start(..); fn pack_out(..); }` (`:181-188`). Only test hosts implement them (`TestHost`, `SlowHost`, `FakeHarness`, `:406-557`, `cfg(test)`). The dispatcher treats `pack_failed` as a wait and calls `pack_out` again at every tick (`src/factory/run/after.rs:119-134, 347-386`) and after a restart (`interrupted`, `:164`); `running` calls `pack_out` after a `Failed` end (`:87`). This Cycle leaves `trait Harness` and its test hosts as they are: the sandbox host runs a `HarnessSpec`'s command, not a `Harness`.

F-2. **The worker's side.** `prepare_worker` (`worker.rs:201`) removes `out/run`, empties `workers/<worker>` except the real folders `build` and `cache` (`KEPT`, `:41`; `empty_work`, `:353`, using `remove_dir_all`, which recurses holding one descriptor per level), makes the clone from `in/pack` (`index_pack`, `:371`), sets `in/refs`, checks out the primary, opens `RepositoryService::open_at(data)`, sets the worker's identity, enables publication off, materializes the worktree and last writes `out/run`. `pack_worker` (`:278`) answers `NotThisRun` unless `out/run` names the run, collects every local branch with `peel_to_commit` (`:307`), requires its name to be UTF-8 (`:303`), and writes `out/pack` with libgit2's `PackBuilder` (`:313-334`) and `out/refs` (`:341`). Both are library-only.

F-3. **libgit2 always writes deltas** (git2 0.20.4's `PackBuilder` has no setting; libgit2 1.9.7 `pack-objects.c:341, 357-359, 1361` writes `REF_DELTA`), and its indexer accepts `OFS_DELTA`, `REF_DELTA` and thin packs. libgit2 reads a repository's configuration with `stat` and then a blocking read (`futils.c:239-253`), so a FIFO in place of a configuration file blocks it; `git2::opts::set_search_path` is `unsafe`.

F-4. **The exchange.** `src/factory/exchange.rs`: `WorkerFolders { input, output, work }` (`:35-42`); `ExchangeBounds` (`:47-68`); eight `ExchangeRefusal` codes (`:90-122`); `read_returned` (`:367`) opens with `O_NOFOLLOW | O_NONBLOCK` and `fstat`, checks the pack's length and header (`:382`); `index_returned` (`:531`) streams into `odb.packwriter()`; refusals flag with rule `exchange` (`run/after.rs:433-450`); `prepare_folders` (`:218`) makes the folders 0700 and refuses a link or a folder others can access (`:252-267`), and `holding` waits while it refuses (`run.rs:1430-1436`). `exchange_tests.rs` builds packs with libgit2 (`pack_of`, `:46`), pins `BOUNDS` (`:177`) and `refusal_rows` (`:250`), whose "a corrupt body" and "a truncated pack" expect `pack_refused`.

F-5. **The run's request** is built in `started` (`src/factory/run.rs:1488-1543`) and, with an empty prompt, in `request_of` (`run/after.rs:46-56`). `AgentDefinition` carries `harness` (pattern `^[a-z][a-z0-9-]{0,63}$`) and `model` (`src/factory/agent.rs:20, 241`). Every test agent has `harness: claude`, and the tests' `World` writes a `factory.toml` with no harness (`dispatcher_tests.rs:57, 433-449`).

F-6. **The dispatcher.** `Dispatcher::new(.., polls, sleep)` (`src/factory/dispatcher.rs:1063`), `with_host(host, publisher)` (`:1095`), whose publisher serves the polls (`:1578-1581`); `hosted` (`:1157`); `live` (`:1042`); `wait` (`:1995`) asks `finished()` once a second; `draining` (`:2109`); `trait Polls` (`:54-56`); `ServicePolls` (`:61`); `DispatcherOptions::clock` (`:409`), which `tests/remote_polling.rs:3671` builds; the pause is computed in `assemble` (`:319`).

F-7. **`factory run` in the CLI.** `answer_run` (`src/bin/manyhands-cli/dispatcher.rs:497`): the options, `command_unavailable` for `--once` and `--until-idle` (`:526-536`), the directory, `factory.toml` (`read_factory_config`, `:469`), the folders, the lock, the store, and `Dispatcher::new(.., &mut polls, ..)` (`:596`). `factory_run` (`:617`) answers `platform_unsupported` off Linux. Its tests (`dispatcher_tests.rs`) run it through a `RunEnvironment`: `run_with` (`:851`), `run_answers_factory_running_for_a_held_lock_and_invalid_path_for_a_fifo` (`:1088`) and `an_interrupt_stops_a_run_after_its_first_tick` (`:1218`, which builds its own `RunEnvironment` at `:1232`) run without `--dry-run`.

F-8. **`factory.toml`.** `src/factory/config.rs`: `read_factory_config(directory)` (`:219`), called by `setup.rs:431`, `status.rs:149`, the CLI (`dispatcher.rs:469`), `config_tests` and `tests/remote_polling.rs:3663`; `parse_factory_config(text)`; `FactoryConfig` (`:61`), literals at `config_tests.rs:70, 94`; the top-level keys (`:281-290`); `ConfigProblemCode::ALL` (twenty, `:95-140`), pinned against three schemas (`tests/read_contract.rs:859-878`); `CONFIG_TEMPLATE` (`:37-57`), pinned by `setup_tests.rs:478, 499`, `tests/cli/factory.rs:2336` and `the_settings_parse` (`config_tests.rs:50`).

F-9. **Pauses.** `PauseReason::ALL` (eleven, `src/factory/pause.rs:54-69`), pinned against `factory_status.schema.json` (`tests/read_contract.rs:900`); `serving(&PauseInput)` (`:162`); `PauseInput` built at `dispatcher.rs:319` and `pause_tests.rs:156`; `skips_and_pauses` (`pause_tests.rs:274`).

F-10. **Codes and the catalog.** `result_codes!` (`src/results.rs:527-560`, the factory's at `:719-721`); `recovery()`'s exhaustive match (`src/repository/mutation/outcome.rs:789`); `DESIGN_CODES` and messages (`src/results_tests.rs`); `every_result_code_has_a_golden_or_a_reason_no_fixture_can_produce_it` (`tests/mutation_contract.rs:2045`) with its two lists (`:1915`, `:1985`); the schemas' `code` enums (`tests/read_contract.rs:1304, 1572`); the skills' code lists; the CLI contract (`:1173`). `COMMANDS` (`src/bin/manyhands-cli/catalog.rs:424`; the factory's at `:1515-1560`), `dispatch()` (`dispatch.rs:592`); `tests/cli/inventory.rs` (`:516`, `NO_INPUT` `:35`, `DATA` `:123`, `rfc_commands()` `:462`, which reads the contract's taxonomy); `catalog_tests.rs:132-137, 182`; the help goldens; `tests/cli/factory.rs:2261, 2455`; `DATA_ROOTS` (`tests/mutation_contract.rs:1705`), `CLI_CASES` (`tests/support/cli.rs:236`), `contract_enumerations()` (`tests/read_contract.rs:730`). `CliEnv` always sets `MANYHANDS_FACTORY_DIR` (`tests/support/cli.rs:104-110`). The CLI test target runs on Windows and macOS too (`build.yml:117`).

F-11. **No hidden verb**: `main` (`src/bin/manyhands-cli.rs:75-79`) parses every argument list with the catalog's clap tree.

F-12. **Processes and `unsafe`.** The notice command (`src/factory/notice.rs:157-216`) is the only production child. Tests run a child by executing the test binary with `--exact <test>` and a marker variable (`src/repository/local_sync/run_tests.rs:562-632`; `src/factory/lock_tests.rs:58-66`); libtest prints `running 1 test` first and takes arguments after `--` as filters. The crate already has `unsafe` (`src/runtime.rs:29`, `src/bin/manyhands-cli.rs:91`, `interrupt.rs:69, 87`, `src/startup_reporting.rs:65`, `src/drafts/protect/windows.rs`) and `pre_exec` in test support (`tests/support/cli.rs:75-86`), but no `process_group`, `prctl`, `kill` or `keyctl` in `src/`. `libc` 0.2.189 is a direct dependency with `SYS_keyctl` for x86_64 (250) and aarch64 (219); `flate2` 1.1.10 and `sha1` 0.11.0 are transitive, and adding both changes only the root package's dependency list.

F-13. **Logs**: only `notices.log` (`dispatcher.rs:1948`), in `logs/` (0700, `setup.rs:242`).

F-14. **The tools.** bubblewrap is on the planning machine's `PATH` only through the harness wrappers; pasta (nixpkgs `passt`; `pasta` is a link that must be called by that name) and `ip` as F-15 says. CI installs neither (`build.yml:37-53`). The Nix daemon's socket is mode 0666, reachable through a read-only bind, and `/etc/nix/nix.conf:21` lists the operator in `trusted-users`; the Nix manual says a trusted user is root-equivalent and that fixed-output derivations build without a private network namespace.

F-15. **The experiments**, with `pasta --config-net --quiet` around `bwrap`:

1. pasta's defaults forward the host's loopback ports in (`-T auto`), map the gateway to the host, and bind ports a listener opens inside on the host (`-t auto`, `-u auto`); `-t none -u none -T none -U none --no-map-gw` closes all four.
2. A host listener on `0.0.0.0` answers inside at the host's other addresses (IPv4, IPv6, `::ffff:` forms); IPv6 link-local addresses go out; a copied `/32` route beats a `/16` blackhole. `ip rule add to <prefix> prohibit priority 100`, added by pasta's root before bwrap, makes each fail at once with `EACCES`; no rule but `local` precedes priority 100; a bwrap with `--unshare-user --uid --gid --cap-drop ALL` cannot remove a rule.
3. DNS through `--dns-forward 198.18.0.53` works, also when the host's resolver is on `127.0.0.53` or `127.0.0.1`. bwrap refuses to bind onto a link ("Can't mount on symlink destination"); binding at the link's resolved target under a private `/run` works.
4. SIGTERM reaches the harness only through the process group of bwrap's process 1; SIGKILL to pasta ends the sandbox about a millisecond after `waitpid` returns; pasta exits with its command's status (143 for SIGTERM, 137 for SIGKILL, 1 for a bwrap that cannot start its command, 125 passed through).
5. A killed parent leaves pasta running unless pasta has a parent-death signal; a pasta killed while its command has not yet executed bwrap leaves that command, and then the sandbox, running.
6. pasta closes inherited descriptors beyond the standard three. For about 30 ms after pasta starts, the only child of pasta's child can be `ip`, not bwrap's process 1.
7. A key added to the dispatcher's session keyring is readable inside; with a new session keyring joined, `/proc/keys` still lists the operator's keys, and a key with user-read permission still gives its payload. A harness can make a nested user namespace, `chmod` a bind-mounted folder's root, or `chmod 000` a folder.
8. A Rust test binary runs in a root holding only the system folders, `/nix` and the binary.
9. A FIFO in place of a clone's `.git/config` hangs git in a read-only bind until killed; so do a FIFO `.git/shallow`, `info/grafts`, commit-graph, or a configuration `include.path` naming a FIFO, with libgit2 1.9.7.
10. pasta runs its command as process 1 of a new process namespace of its own, so bwrap's `--info-fd` `child-pid` under pasta is a number in that namespace, not the host's. A stage's command inherits the dispatcher's standard input unless the host gives it another; through pasta and bwrap a sandbox read text typed at a pseudo-terminal standing for the operator's and wrote escape sequences to it. A bwrap that fails after cloning its child (an `info` file it cannot write) exits 1 and leaves the child blocked in the stage's process group. Inside pasta's namespace the host's `docker0` and `tailscale0` addresses and most of its IPv6 addresses are absent, so the host's addresses must be read on the host.

## Part A: The Tools, Devenv, CI And The Test Gate (K-1, K-15)

`src/factory/sandbox.rs` has `Tools { bwrap, pasta, ip }` and `Tools::find(path: &OsStr) -> Result<Tools, MissingTool>`: for each name, in the order `bwrap`, `pasta`, `ip`, the first absolute entry of `PATH` holding an executable regular file of that name (links followed to check, the path kept as found).

`devenv.nix` gains `bubblewrap`, `passt` and `iproute2` (`devenv.lock` unchanged) and `env.MANYHANDS_REQUIRE_SANDBOX = "1"`. The Build workflow's Linux step installs the three, and a Linux step after it runs `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` when that key exists; CI does not set the variable (decision 4). AGENTS.md's Development section gains decision 15's sentence.

`src/factory/sandbox_support.rs` (`cfg(test)`): `sandbox_or_skip(test: &str) -> Option<SandboxKit>`, where `SandboxKit { tools: Tools, program: WorkerProgram, scratch: TempDir }`: the tools found on the test process's `PATH` and `host::sandbox_starts` passing with test settings (no Nix daemon, no `sandbox_paths`), or, when `MANYHANDS_REQUIRE_SANDBOX` is `1`, a panic naming what failed, and otherwise `None` after an `eprintln!` naming the reason. Task 1 checks only the tools and a bare `bwrap --unshare-all --ro-bind / / true` until Task 6a.

## Part B: The Sandbox Builder (K-2, K-3, K-4)

`sandbox.rs` builds argument lists and environments; it starts nothing, and its tests need no tools.

```rust
pub enum Shape { Prepare, Harness, Pack }
pub struct Mount { pub source: PathBuf, pub target: PathBuf }   // equal for a real worker; different for a check's scratch worker
pub struct WorkerMounts { pub work: Mount, pub input: Mount, pub output: Mount }
pub struct Blocked { pub address: IpAddr, pub prefix: u8 }

pub struct SandboxSpec<'a> {
    pub shape: Shape,
    pub tools: &'a Tools,
    pub program: &'a WorkerProgram,          // Part C
    pub mounts: &'a WorkerMounts,
    pub control: &'a Path,                   // exchange/<worker> (or the scratch's): launch's files, never mounted
    pub read_only: &'a [PathBuf],            // sandbox_paths, canonical and allowed (Part F)
    pub masks: &'a [Mask],                   // credential files inside them, computed before this spawn (decision 19, R-26)
    pub nix_daemon: bool,                    // decisions 10 and 17
    pub resolv_target: Option<&'a Path>,     // Harness: /etc/resolv.conf resolved through its links
    pub blocked: &'a [Blocked],              // Harness: the addresses launch prohibits
    pub chdir: &'a Path,                     // the worktree for Harness, the work folder's target otherwise
    pub uid: u32, pub gid: u32,
    pub passed: &'a [(OsString, OsString)],
}
pub struct Mask(pub PathBuf);              // a credential file covered with an empty file (decision 19)
pub struct SandboxCommand { pub program: PathBuf, pub args: Vec<OsString>, pub env: Vec<(OsString, OsString)> }
pub fn command(spec: &SandboxSpec, inner: &[OsString]) -> SandboxCommand;
pub fn seccomp_program(arch: Arch) -> Vec<u8>;
```

Every sandbox is started through the worker program's `launch` stage (Part C), which opens the descriptors bwrap needs and executes it. `command` answers: for `Prepare` and `Pack`, the program's `launch` stage; for `Harness`, pasta with `--config-net --quiet -t none -u none -T none -U none --no-map-gw --dns-forward 198.18.0.53 --` and then the `launch` stage. `launch`'s arguments name the stage, the control folder, the prohibited addresses (`Harness` only), `--`, bwrap and bwrap's arguments; `env` is K-3's passed variables only, for pasta and `launch` themselves. The bwrap arguments, in order:

1. `--die-with-parent --new-session --unshare-user --uid <uid> --gid <gid> --cap-drop ALL --unshare-pid --unshare-ipc --unshare-uts --unshare-cgroup-try`, `--unshare-net` for `Prepare` and `Pack`, `--seccomp 3` and `--info-fd 4` (descriptors `launch` opens).
2. `--clearenv`, then one `--setenv` per variable of K-3.
3. `--ro-bind-try` of `/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64` and `/etc`; `--ro-bind /nix/store /nix/store` and `--ro-bind-try /nix/var/nix/profiles /nix/var/nix/profiles` when `/nix/store` exists; `--ro-bind /nix/var/nix/daemon-socket /nix/var/nix/daemon-socket` only when `nix_daemon`; `--proc /proc`; `--dev /dev`; `--tmpfs /tmp`; `--tmpfs /run`; `--ro-bind-try /run/current-system /run/current-system`; `--perms 0700 --dir /run/user/<uid>`; `--ro-bind <program> /run/manyhands/bin/manyhands-cli`; for each `read_only` entry `--ro-bind <path> <path>`, then its masks (`--ro-bind /dev/null <file>`).
4. By shape, at each mount's `target`: `Prepare`: `--bind` work, `--ro-bind` input, `--bind` output. `Harness`: `--bind` of work's `repo`, `data`, `home`, `build` and `cache` (never work itself, R-14), and `--ro-bind <control>/resolv.conf <resolv_target>` (bwrap makes the target's folders in its own root when they are not mounted). `Pack`: `--ro-bind` work and input, `--bind` output, and `--tmpfs /run/manyhands/home` (under the sandbox's own `/run`, not under work, so it needs no folder of the worker), which `HOME` names for this shape.
5. `--chdir <chdir>`.
6. `--`, then the inner command.

Nothing else is mounted: no other part of the operator's home or the factory directory, and no exchange folder in the `Harness` shape (the harness cannot write `out/run`, C06b obligation).

**The seccomp program** (decision 18): a classic BPF program that checks the architecture (x86_64 or aarch64; any other is refused with `EPERM` for every system call, so a mismatch fails closed), refuses the x86_64 x32 system-call range, and answers `EPERM` for `keyctl`, `add_key` and `request_key` (x86_64 250, 248, 249; aarch64 219, 217, 218), allowing every other call. `seccomp_program` builds its bytes; `launch` writes them to a pipe that becomes descriptor 3.

**K-3's variables.** Passed when set: `PATH` (with `/run/manyhands/bin:` first, relative entries dropped), `LANG`, `LANGUAGE`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES`, `TZ`, `TZDIR`, `LOCALE_ARCHIVE`, `SSL_CERT_FILE`, `NIX_SSL_CERT_FILE`, `NIX_PATH`, `USER`, `LOGNAME`; `NIX_REMOTE=daemon` only when `nix_daemon`. Set: `HOME=<work>/home`, `TMPDIR=/tmp`, `XDG_RUNTIME_DIR=/run/user/<uid>`, `MANYHANDS_DATA_DIR=<work>/data`, `CARGO_HOME=<work>/cache/cargo`, `CARGO_TARGET_DIR=<work>/build/cargo`, `XDG_CACHE_HOME=<work>/cache/xdg`, `npm_config_cache=<work>/cache/npm`, `NO_COLOR=1`, and in tests the program's `extra`. The names a probe checks absent are a `const`: `SSH_AUTH_SOCK`, `MANYHANDS_FACTORY_DIR`, `DBUS_SESSION_BUS_ADDRESS`, `DISPLAY`, `WAYLAND_DISPLAY`, `XAUTHORITY`, `GH_TOKEN`, `GITHUB_TOKEN`, `GIT_ASKPASS`, `SSH_ASKPASS`.

**The prohibited addresses** (`Harness` only; decision 8, RFC decision 19, R-16): `169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254/128` and `100.100.100.200/32` (Alibaba's metadata address) always, and every non-loopback address of the host's interfaces, read by the host in its own namespace (F-15 10) when `start` begins, with `ip -j addr show` (a short child the host waits for), and passed to the harness's `launch`; a failed read ends the run `failed:harness_failed` (fail closed). IPv6 rules are skipped when the namespace has no IPv6 (`/proc/net/if_inet6` absent).

## Part C: The Worker's Side In The Sandbox (K-5, K-6)

**The internal entry.** `main` (`src/bin/manyhands-cli.rs`) checks, before `parse::parse`, whether its first argument is exactly `--factory-worker`; if so it calls `manyhands::factory::run_stage(&args[2..], &mut stdin, &mut stdout)` and exits with its status (R-1). `src/factory/stage.rs`:

```rust
pub fn run_stage(args: &[OsString], input: &mut dyn Read, output: &mut dyn Write) -> i32;
```

| Stage | Reads | Does | Exit |
| --- | --- | --- | --- |
| `launch` | its arguments: the stage, the control folder, optional prohibited addresses, `--`, bwrap and its arguments | sets its own parent-death signal (SIGKILL); adds the prohibit rules with `ip` when given, and on a failure writes the stage's marker and exits 125; opens `<control>/info-<stage>` for writing (created, mode 0600) and a pipe holding the seccomp program, and makes them descriptors 4 and 3 for bwrap; executes bwrap. The marker is `<control>/launch-failed-<stage>`; the host removes both files before it spawns the stage | bwrap's; 125 as above |
| `prepare` | `in/request` (JSON) | K-6, then `prepare_worker` | 0; 1 on failure |
| `pack` | `in/request` | walks the clone's `.git` with `lstat`, without following links and bounded by the exchange's object count: any entry that is not a regular file or a folder, any `shallow`, `info/grafts`, `objects/info/alternates`, `objects/info/commit-graph` or `objects/info/commit-graphs`, a `commondir` or `gitdir` directly in `.git` (those under `.git/worktrees/<name>/`, which `prepare_worker`'s worktree makes, are allowed as regular files), a file over the pack bound, and any `include` or `includeIf` key in `.git/config` (read with `O_NONBLOCK` after the walk) is a worker's fault; then `pack_worker` (Part E) | 0 (an empty pack for a worker's fault); 3 for `NotThisRun`; 4 when it cannot read `in/` or write `out/` (any other status, bwrap's own 1 among them, is a stage failure the host maps as Part D says) |
| `probe` | a `ProbeTargets` (JSON) in the file its argument names (the host writes it under the check's control folder) | the probes of Part G | 0, the `ProbeReport` as the last line of stdout; 1 on a malformed input |
| other, none | | | 2 |

Every stage exits 2 off Linux. A stage writes to stderr only a line naming a failure. The request is a file the host writes (`in/request`, mode 0600, before `prepare` and before every `pack`), not a pipe, so `start` never blocks on it. `WorkerRequest` (serde, private) holds every `RunRequest` field and the exchange's bounds.

**The worker program.** `WorkerProgram { path, prefix, selector, extra }`: in production the program is `std::env::current_exe()` read when `factory run` starts, the prefix `["--factory-worker"]`, and the stage and its arguments follow (`StageSelector::Arguments`). Under `cfg(test)`, `StageSelector::Variable`: the test binary with `--exact factory::stage_tests::worker_child --nocapture`, the stage and its arguments as one JSON array in `MANYHANDS_TEST_WORKER_ARGS`, set by `launch` inside bwrap (`--setenv`) and in pasta's environment (R-11); `worker_child` returns unless that variable is set, and otherwise ends the process with `std::process::exit` after `run_stage`, so the report is the last line.

**K-6, before each run, in `prepare`:** walk `<work>` without following links, iteratively (no descriptor held per level), giving every folder `u+rwx`; for each of `build`, `cache`, `build/cargo`, `cache/cargo`, `cache/xdg` and `cache/npm`, remove it when it is not a real folder and make the folder; remove from `cache/cargo` `config`, `config.toml`, `credentials` and `credentials.toml`, and from `cache/npm` `.npmrc` (decision 5), each as what it is; then empty the rest of `<work>` except `build` and `cache` with the same iterative removal (in place of `remove_dir_all`), and make `home` empty. A step that fails fails `prepare`; a tree too deep for a path is a Known Limit (the worker's runs end `prepare_failed`, which Cycle 06c's backoff reports, until the operator removes `workers/<worker>`).

## Part D: The Host (K-7, K-8, K-10)

`src/factory/host.rs`, its process calls in `src/factory/process.rs`:

```rust
pub struct SandboxSettings { pub directory: PathBuf, pub tools: Tools, pub program: WorkerProgram,
    pub harnesses: BTreeMap<String, HarnessSpec>, pub read_only: Vec<PathBuf>,                  // masks are computed from read_only before each spawn
    pub nix: NixSetting, pub uid: u32, pub gid: u32, pub passed: Vec<(OsString, OsString)>,   // nix: decided when factory run starts
    pub clock: Arc<dyn Clock>, pub sleep: Box<dyn FnMut(Duration)>, pub pack_deadline: Duration }
pub enum NixSetting { Off, Untrusted }       // decisions 10 and 17
pub struct SandboxHost { .. }   pub struct SandboxRun { .. }
impl WorkerHost for SandboxHost { .. }  impl WorkerRun for SandboxRun { .. }
impl SandboxRun { pub fn end(&mut self, grace: Duration); }
impl Drop for SandboxHost { .. }
pub fn sandbox_starts(settings: &SandboxSettings, scratch: &Path) -> Result<(), String>;
```

**`process.rs`** holds every new `unsafe` (R-2): `spawn`, which sets `process_group(0)` and a `pre_exec` closure (`prctl(PR_SET_PDEATHSIG, SIGKILL)`, an exit if `getppid()` is no longer the dispatcher, and `keyctl(KEYCTL_JOIN_SESSION_KEYRING, NULL)` failing closed); `set_parent_death_signal()` for `launch`; `inheritable(fd)` (clearing `FD_CLOEXEC` for `launch`'s descriptors 3 and 4, after `dup2`); `signal_group`, `signal_process`; and `keyring_call(call) -> io::Result<()>`, which the probe uses to try `keyctl`, `add_key` and `request_key`. uid and gid come from `/proc/self`'s metadata.

**The mechanism for K-7 and K-8**, which Tasks 6a and 6b's tables test and their checkpoints may change without changing an outcome:

- Every stage's standard input is `/dev/null`; its standard output and error are pipes the log's pumps drain (the probe's standard output excepted: the host reads its report); nothing inherits the dispatcher's terminal (F-15 10; R-27).
- `start`: refuse an unknown harness with `HarnessFailed`; write `in/request`; open the log (K-10); remove the stage's `info` and marker files; spawn `prepare`; keep the worker's `Live { request, stage, child, ending, kill_at, deadline, status, ended }`. Nothing blocks.
- A stage is complete when its outermost process has been reaped, its process group has been sent SIGKILL (which catches a child a failed bwrap left blocked, F-15 10), and, for `prepare` and `pack`, bwrap's process 1 (read from `info-<stage>`, a host process ID there because no pasta is involved) is gone or a zombie, judged by its state and its start time (field 22 of `/proc/<pid>/stat`, read after the last `)`). For a `prepare` or `pack` stage whose process 1 never appeared (no `info-<stage>`), the stage is complete when its outermost process is reaped and its group killed. For the harness, pasta's command (`launch`, then bwrap) is process 1 of pasta's own process namespace (F-15 10), so its exit takes every other process of that namespace with it; the starting mechanism treats the harness as complete when pasta is reaped and pasta's group killed, and the checkpoint confirms or replaces that test (U-7). `finished()` checks this at each asking and never blocks.
- The next stage starts only when the current one is complete. `ending` stops only the step from `prepare` to the harness; after a harness that `end` stopped, `pack` runs as after any harness (C06c obligation 1).
- `end(grace)` sets `ending` and returns at once: a `prepare` or `pack` stage gets SIGKILL to its process group; the harness's processes get SIGTERM to the process group of bwrap's process 1, found from pasta by the host's `/proc/<pid>/task/<pid>/children` (U-7); if none is found yet, pasta's group gets SIGKILL at once; otherwise `kill_at` is set, and the first asking at or after it sends SIGKILL to pasta's group. A stage the host ended this way is not the worker's fault (R-24): `prepare` ends `failed:prepare_failed`, `pack` `failed:pack_failed`.
- `pack_out` (blocking, as C06b's interface has it): end any live run of the worker at once and without its own `pack` stage, and wait, through the settings' sleeper in 10 ms steps, until it is complete; write `in/request`; spawn `pack` and wait until it is complete or `pack_deadline` (10 minutes) passes on the settings' clock, then SIGKILL it and wait until it is complete.
- A `pack` stage that a signal the host did not send ended, or that its deadline ended, is the worker's fault (decision 16): the host empties `out/`, writes an empty `out/pack` and `out/refs`, and treats the stage as having exited 0, so the dispatcher's reading refuses it (`pack_malformed`) and flags the ticket.
- The harness ends `failed:harness_failed` when pasta could not be spawned, when the host could not read its addresses, or when `<control>/launch-failed-harness` exists after pasta exits (`launch` writes it outside bwrap); any other status of pasta is the harness's (R-17). A `launch` of `prepare` or `pack` that fails ends that stage as K-7 says.
- The masks (Part F) are looked for again before each spawn; a masked name that is not a regular file fails the stage before it is spawned (`prepare_failed`, `harness_failed` or `pack_failed`; the log names the reason without a path) (R-26).
- `pack`'s statuses: 0 success; 3 `NotThisRun`; 4 `PackFailed` (it could not read `in/` or write `out/`); 1, the status of a bwrap or `launch` that could not set the stage up, `PackFailed`; a signal the host did not send, the deadline, a panic (101) or any other status, the worker's fault.
- Nix: the setting is decided when `factory run` starts and kept for the host's life (R-25).
- `Drop` SIGKILLs every live stage's process group and reaps each child.

**The run's log** (K-10): `logs/run-<run>.log`, created with `O_NOFOLLOW | O_CREAT | O_APPEND`, mode 0600, by `start`. Every stage's stderr, and the harness's stdout, go to pipes that a pump thread per pipe copies into the log, removing `ESC`-introduced sequences, C1 controls (`U+0080` to `U+009F`) and C0 controls other than newline and tab, and stopping at 64 MiB for the run with one line saying so (R-15). A pump ends when its pipe closes; a harness's background process that keeps a pipe open is killed with its sandbox. The harness writes only into its pipes.

## Part E: The Returned Pack (K-9)

`src/factory/pack.rs`:

- `objects_to_return(clone, tips: &[(Vec<u8>, Oid)], given: &[Oid], bounds: &ExchangeBounds) -> Result<Vec<Oid>, WorkerFault>`: for each tip that is a commit, the commits a revwalk reaches with every `given` hidden, each followed by its tree's trees and blobs that are not in the given commits' trees (read once into a set, a subtree in the set skipped whole); a tip that is not a commit contributes its own object. Trees are walked iteratively with a depth bound of 128. Gitlinks are skipped. A tree deeper than the bound, an object that cannot be read, more objects than `pack_objects`, an object over `object_bytes` or a total over `inflated_bytes` is a `WorkerFault`.
- `write_pack(clone, objects, out, limit) -> Result<(), PackError>`: a version 2 pack of whole objects, each deflated with `flate2`'s zlib encoder, the SHA-1 trailer from `sha1` (decision 9); more than `limit` bytes written is a `WorkerFault`.
- `scan_pack(reader, length, header, bounds) -> Result<(), ExchangeRefusal>`: types 6 and 7 are `pack_delta`; other unknown types, a size header over 10 bytes, a zlib stream that is short, overlong or fails, and a trailer that is not exactly the last 20 bytes are `pack_malformed`; a declared size over `object_bytes` is `object_too_large`; a running total over `inflated_bytes` is `inflated_too_large`. It holds one input and one output buffer.

`pack_worker` lists every local branch with its direct target and its name as bytes; it writes `out/pack` and then `out/refs` (each branch, its target), and on any `WorkerFault` (a name that is not a valid ref name in UTF-8 among them) empties `out/` and writes an empty `out/pack` and an empty `out/refs` instead (R-18). Only a failure to read `in/` or to write `out/` exits 1 (`pack_failed`).

`read_returned` calls `scan_pack` on its open descriptor after the header's checks and seeks back to 12. `ExchangeBounds` gains `object_bytes` (512 MiB) and `inflated_bytes` (4 GiB) (R-5); `ExchangeRefusal` gains `pack_delta`, `object_too_large` and `inflated_too_large`. `flate2` and `sha1` become direct dependencies with default features at the locked versions.

## Part F: `factory.toml`, The Run Request And The Pause (K-11, K-12)

`FactoryConfig` gains `harnesses: Vec<HarnessSpec>`, `sandbox_paths: Vec<PathBuf>` and `nix_daemon: bool` (default false; decision 17). The template gains, before the first table header, `# sandbox_paths = ["/opt/toolchains"]` and `# nix_daemon = false` with their `##` lines, and after the agents the commented `[harness.my-tool]` table with `command` and `model_args`.

`HarnessSpec { name, command, model_args }` (decision 12). Its problems: a name not matching the agent definitions' pattern is `invalid_name`; a `harness` that is not a table of tables, or a `command` or `model_args` that is not an array of strings, is `wrong_type`; no `command` is `missing_key`; an empty `command` is `empty_list`; an argument that is empty or holds a control character, a `{...}` other than `{prompt}` and `{worktree}` in `command` or other than `{model}` in `model_args`, or no argument of `command` holding `{prompt}`, is `invalid_command`; another key is `unknown_key`. `nix_daemon` that is not a boolean is `wrong_type`. A `sandbox_paths` entry that is not absolute, has a `.` or `..` component or a control character is `invalid_sandbox_path` at parse time.

**`refuse_sandbox_paths(config, roots: &RefusedRoots) -> Result<(Vec<PathBuf>, Vec<Mask>), Vec<ConfigProblem>>`**, a new function (`read_factory_config` keeps its signature; R-22), which `factory run` and `factory check` call: each existing entry is canonicalized, and refused with `invalid_sandbox_path` when it is, holds or lies in the factory directory, the operator's Manyhands data directory, a refused credential path, or `/proc`, `/sys`, `/dev`, `/run` or `/tmp`; or when it is or holds the operator's home (an entry under the home is allowed, decision 13). The refused credential paths are, under the home: `.ssh`, `.gnupg`, `.config/gh`, `.git-credentials`, `.netrc`, `.aws`, `.config/gcloud`, `.kube`, `.docker`, `.password-store`, `.local/share/keyrings`, `.mozilla`, `.config/chromium`, `.config/google-chrome`, `.config/herdr` (`scripts/ticket-loop:43-49`), `.claude`, `.claude.json`, `.codex`, `.local/share/opencode`, `.config/opencode`, `.cache/opencode`, `.local/state/opencode` (`:363-365`). It answers the canonical entries. Their masks (decision 19, R-26) come from a fixed list of names looked for, without a walk, directly inside each entry and in its `.cargo` folder: `credentials`, `credentials.toml`, `.npmrc`, `.pypirc`, `.netrc`, `.git-credentials` and `.docker/config.json`; `sandbox::masks(entries) -> Result<Vec<Mask>, MaskRefusal>` computes them again before each sandbox is spawned, and a name that exists as anything but a regular file refuses that spawn. A refused credential folder inside an entry makes the entry refused, so no folder is ever masked. A missing entry is not a problem here; the start check fails on it (R-6).

**Expansion.** `HarnessSpec::expand(prompt, worktree, model)`: the command with `{prompt}` and `{worktree}` replaced in every argument, and, when the agent names a model and the harness has `model_args`, those with `{model}` replaced put right after the first element (R-7); no shell. **The run request**: `RunRequest` gains `harness` and `model`, filled in `started` and, when the agent is still defined, in `request_of`.

**The pause** (decision 7, R-19): `PauseInput` gains `harnesses: Option<&'a BTreeSet<String>>`; `None` checks nothing (so every existing test and library caller is unchanged), and `Some` pauses an agent whose `harness` is not in the set with `harness_unavailable`, after the agent's own definition reasons. The dispatcher takes it through a new `Dispatcher::with_harnesses(set)`, and `survey` (`src/factory/dispatcher.rs:388`, called only by `src/factory/status.rs:162`) through a new `Option` argument; `status` (`status.rs:108`) keeps its signature, which its tests call, and calls a new `status_with_harnesses(directory, lock, probe, harnesses)` with `None`, which the CLI's `factory status` calls with the set. `DispatcherOptions` does not change. On Linux the CLI gives `Some(runnable_harnesses(config, allowed, path))` to `factory run`, `factory run --dry-run` and `factory status` (off Linux, `None`; `allowed` is the `sandbox_paths` entries `refuse_sandbox_paths` allowed, and none when it refused the file): `factory.toml`'s harnesses whose program (the first argument of `command`) exists, as an absolute path or on the sandbox's `PATH` (K-3's, with relative entries dropped), in a folder the sandbox mounts (`/run/current-system`, `/nix/store`, the system folders, the allowed `sandbox_paths`), for `--dry-run` too.

## Part G: `factory check` And The Probes (K-13)

`src/factory/check.rs`: `CheckInput`, `NixTrust { NoDaemon, Untrusted, Trusted, Unknown }`, `CheckReport { ready, checks }`, `Check { name, state, reason }`, `CheckState { Ok, Failed, Missing, Skipped }`, `check(input, sleep, clock)`.

**The scratch worker.** A temporary folder in the system's temporary directory holding `work/{repo,data,home,build,cache}`, `in`, `out` and its control folder, mounted at the targets a worker named `.check` has under the factory directory (`Mount { source, target }`); nothing is created under the factory directory; the folder is removed after. `.check` is not a valid worker name.

**The checks**, in order, each `Skipped` when one it needs has not passed: `bwrap`, `pasta`, `ip` (`Missing` when not found); `nix_daemon` (skipped when a tool is missing; `Ok` with no daemon socket, with `nix_daemon = false`, or with the daemon reporting the operator untrusted; `Failed` when `nix_daemon = true` and the operator is trusted or unknown); `sandbox_paths` (each allowed entry exists; the masks listed in `reason`); `sandbox` (a `Prepare`-shaped scratch sandbox runs `probe` with no targets); `network` (the `Harness`-shaped scratch sandbox does the same); then one `probe` in the `Harness` shape, whose targets give these checks:

| Check | Hazard | Probe inside | Passes when |
| --- | --- | --- | --- |
| `home` | the operator's files | lists the operator's home path | it holds only the folders that lead to the scratch worker's targets and to allowed `sandbox_paths`; `HOME` is empty |
| `keys` | keys and the factory's data | `stat` each path | none exists: `~/.ssh`, the operator's Manyhands data directory, each existing refused credential path, the factory directory's `store.sqlite3`, `data`, `clones`, `logins`, `logs` and `exchange`; each masked file reads empty |
| `agent` | the SSH agent | variable and path | `SSH_AUTH_SOCK` unset; the host's agent socket path absent |
| `variables` | the operator's environment | every variable | none of the absent names is set, and no variable that K-3 neither passes nor sets has the dispatcher's value |
| `sockets` | the desktop and runtime sockets | an abstract socket, paths | a connection to an abstract socket the check listens on outside is refused; `/run/user/<uid>` holds nothing; `/tmp/.X11-unix` absent |
| `keyring` | kernel keys | `keyctl`, `add_key`, `request_key` | each answers `EPERM` (the seccomp program) |
| `terminal` | the operator's terminal | descriptors 0 to 2, `/dev/tty` | none is a terminal, standard input reads end-of-file at once, and `/dev/tty` cannot be opened |
| `loopback` | the host's services | TCP connects | a dual-stack listener the check opens on the host (`0.0.0.0` and `::`) is unreachable inside at `127.0.0.1`, `::1`, the namespace's default gateway and every host address, each within one second |
| `inbound` | ports bound inside | a TCP and a UDP listener | the check picks a port below the ephemeral range, free on the host, and passes it; the probe listens on it (TCP and UDP, `0.0.0.0` and `::`) for six seconds; from the third second the check tries it on `127.0.0.1` and `::1` every 100 ms (TCP connects, UDP datagrams the probe would report); nothing arrives |
| `link_local` | metadata services | TCP connects | `169.254.169.254:80`, `::ffff:169.254.169.254`, `fd00:ec2::254`, `100.100.100.200` and a link-local address of the host each fail at once with `EACCES`, or, for an IPv6 address where the namespace has no IPv6, with a network-unreachable error |
| `nix_store` | the Nix store and daemon | paths | `/nix/store` is readable when it exists outside; the daemon socket exists inside exactly when the settings mount it |

`ready` is true when every check is `Ok`. The probe's logic is library code (`stage::probe`), and two tests show each probe can fail: outside any sandbox, against hazards the test sets up (standard input a pipe the test holds open); and in a deliberately weakened sandbox (pasta's defaults, no rules, no seccomp program, standard input a pipe the test holds open), whose listeners are opened before pasta starts, where `loopback`, `inbound`, `link_local`, `keyring` and `terminal` must report their hazards where the machine has them (R-23). `factory run`'s start check (Part H) is this list from `bwrap` through `nix_store`, with a limit of 60 seconds in all.

**Nix trust.** When `/nix/var/nix/daemon-socket/socket` exists and `nix_daemon = true`, the CLI runs `nix --extra-experimental-features nix-command store info --store daemon --json` (`nix` from `PATH`) with a 10-second limit and reads `trusted`; anything else is `Unknown` (U-5). With `nix_daemon = false` it asks nothing.

**The verb.** `factory check`: a read, refusing `--repo`, no options. It answers `platform_unsupported` off Linux; `invalid_path` when no factory directory can be determined, and `invalid_configuration` for a `factory.toml` problem other than `missing_file`, each with `factory_run`'s data (as `factory run` gives them); otherwise `ok` with `factory_check`'s data. No reason names a path under the operator's home. Human output: one line per check.

## Part H: `factory run` Given Its Host (K-14)

`RunEnvironment` (F-7) gains `sandbox: &mut dyn FnMut(&SandboxQuery) -> Result<SandboxSettings, SandboxRefusal>`, where `SandboxQuery { directory, config, path, home, data_directory }` and `SandboxRefusal { check: &'static str, reason: String }` (R-20). Production fills it with `Tools::find`, `refuse_sandbox_paths`, the Nix trust, the start check and the settings; tests fill it with a stand-in. In `answer_run`, when not `--dry-run`, after the directory and its folders and before the lock, a refusal answers `sandbox_unavailable` with `factory_run`'s data (`path` null, `reason` naming the check, never a path under the home, `problems` the configuration's `invalid_sandbox_path` problems when those are the cause). Then `Dispatcher::new(.., &mut Unused, ..).with_host(&mut host, &mut polls).with_harnesses(set)`; `Unused` answers `internal_error` (R-8). `--dry-run` builds no host, needs no tool, and gives `with_harnesses` the same set.

`sandbox_unavailable`: a new `ResultCode` after the factory's others, blocked (exit 3), "The sandbox's tools are missing or cannot start.", no recovery (`outcome.rs`), produced by a `factory_run` golden. `--once` and `--until-idle` follow C06c obligation 2 and refuse the same way.

## Testing

Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows, which are `cfg(target_os = "linux")` where they need Linux (the CLI target runs on Windows and macOS). Real-sandbox tests begin with `sandbox_or_skip` and use test settings (no Nix daemon, no `sandbox_paths`). Waiting for a real child goes through a real sleeper bounded by the test's script; no test waits for time to pass. No committed test depends on reaching off the machine: the probes' attempts at the gateway and the metadata addresses assert only that they fail, or, in the weakened sandbox, record whether they reached anything (R-21); DNS and outbound connections are ledger records of Task 6a's checkpoint.

The tables, each written first and red against a stub:

| Test | What | Tools |
| --- | --- | --- |
| `factory::sandbox_tests::the_arguments` | each shape's full command and environment from fixed specs (daemon or not, scratch mounts, masks, a resolv target under `/run`, prohibited addresses, `sandbox_paths`) | none |
| `factory::sandbox_tests::the_environment` | K-3 | none |
| `factory::sandbox_tests::the_seccomp_program` | the program's bytes for each architecture, run by a small classic-BPF interpreter in the test over the three calls, another call, an x32 call and another architecture | none |
| `factory::sandbox_tests::tools_are_found_in_order` | `Tools::find` | none |
| `factory::config_tests::harnesses_and_sandbox_paths` | every problem of Part F at parse time, `nix_daemon`, and `refuse_sandbox_paths` (links into refused paths, the home and a folder under it, `/run/user`, the masks found by `sandbox::masks` and a masked name that is a link) | none |
| `factory::config_tests::harness_commands_expand` | expansion with and without a model and `model_args` | none |
| `factory::pack_tests::returned_objects` | a new file, a skipped subtree, a restored blob, a second branch, a branch at a blob, a gitlink, a tree past the depth bound, the object and size bounds | none |
| `factory::pack_tests::the_scan` | `write_pack` passes and indexes; `REF_DELTA` and `OFS_DELTA` entries, an object and a total over the bounds, short and overlong zlib streams, an unknown type, a long size header, trailing bytes; the writer's limit | none |
| `factory::stage_tests::the_cache_configuration_is_removed` | K-6: the entries as files, links and folders; `cache/cargo` as a link; a read-only and a `chmod 000` folder; a deep tree | none |
| `factory::stage_tests::stages_and_their_statuses` | `run_stage`'s exits; the pack stage's walk of `.git` (a FIFO `.git/config`, `shallow`, `info/grafts`, commit-graph, an `include.path`, a link, each a worker's fault without blocking); a worker's fault giving an empty pack | none |
| `factory::stage_tests::the_probe_sees_the_host` | each probe outside any sandbox, against hazards the test sets up, reports each present | none |
| `factory::host_tests::a_run_and_its_stages` | K-7's table, in real sandboxes, with scripted harnesses (a stage whose process 1 never appears, a mask that refuses a stage, `pack`'s private home with no `home` folder in the work folder among them); K-8's standard-input row, through a re-executed test child whose standard input is a pipe it holds open; the log's content, its escapes and its cut | real |
| `factory::host_tests::nothing_outlives_a_run` | K-8's table, in real sandboxes, including a parent killed while its sandbox runs (a re-executed test child), pasta killed while `launch` runs, `end` at each stage with the run's end, an `end` after the end, and `pack_out` with a live run packing once | real |
| `factory::check_tests::the_sandbox_hides_the_host` | every check `Ok` | real |
| `factory::check_tests::a_weakened_sandbox_shows_its_hazards` | R-23 | real |
| `factory::end_to_end_tests::a_sandboxed_run_publishes` | `RunWorld` with the sandbox host and a `drive` variant; `harness_child` commits; ticks until published | real |
| `factory::pause_tests::skips_and_pauses` | rows with `Some` harnesses: an unknown harness, a missing program; `None` pauses nothing | none |
| `tests/cli/factory.rs` | `factory check` refuses `--repo`, and its golden with `PATH` holding no tool (every check after the tools `Skipped`); `factory run`'s `sandbox_unavailable` golden; `--factory-worker probe` with `{}` reports as its last line; `--factory-worker nonsense` exits 2; the off-Linux row with `check` | none |
| `src/bin/manyhands-cli/dispatcher_tests.rs` | `factory check` with no directory answers `invalid_path`; a refusing stand-in answers `sandbox_unavailable` before the lock; `--dry-run` never asks it; `factory status` shows `harness_unavailable` for an agent whose harness `factory.toml` does not name | none |

The scripted harnesses: `/bin/sh -c <script>` (present through `/bin` on NixOS and Debian-like systems), with a readiness marker the test waits for before it calls `end`; and the test binary with `--exact factory::host_tests::harness_child --nocapture` for a script that needs the library (committing in the worktree), mounted read-only at its own path through the settings' `read_only`.

## Named Edits To Pre-Existing Tests

Counts are at the merge.

- E-1. `tests/cli/inventory.rs`: the verb count grows by one; `factory check` joins `NO_INPUT` and `DATA`.
- E-2. The help goldens gain `factory check`.
- E-3. `catalog_tests.rs`: `DESIGN` and the repo rule gain `check`.
- E-4. `tests/cli/factory.rs`: `factory_verbs_refuse_repo` (`:2261`) and the off-Linux test (`:2455`) gain `check`.
- E-5. `src/results_tests.rs`: `DESIGN_CODES` and the messages gain `sandbox_unavailable`.
- E-6. `tests/mutation_contract.rs`: `CODES_NO_MUTATION_GOLDEN_HAS` gains `sandbox_unavailable`; `DATA_ROOTS` gains `factory_check`; `tests/support/cli.rs`'s `CLI_CASES` gains the two goldens' cases.
- E-7. `tests/read_contract.rs`: `contract_enumerations()` gains `factory_check`'s `state`.
- E-8. `pause_tests.rs`: `skips_and_pauses` gains rows; the `PauseInput` literal (`:156`) gains `harnesses: None`.
- E-9. `config_tests.rs`: the `FactoryConfig` literals (`:70, 94`) gain the three fields.
- E-10. `exchange_tests.rs`: `pack_of` and `run_tests.rs`'s `loses_the_tree` (`:3637`) write with `pack::write_pack`; `BOUNDS` gains two fields; `refusal_rows` gains rows; "a corrupt body" and "a truncated pack" expect what the scan answers first.
- E-11. Every `RunRequest` literal in tests gains `harness` and `model`.
- E-12. `src/bin/manyhands-cli/dispatcher_tests.rs`: `run_with`'s `RunEnvironment` and the one built at `:1232` gain a passing sandbox stand-in, so `:1088` and `:1218` keep their assertions.

Revision 2's E-13 is gone: `harnesses: None` leaves every existing test's agents unpaused. Each edit only adds this Cycle's names, fields, rows or stand-ins, except E-10's two changed expectations. Any other pre-existing test that fails is logged as E-13 onward and waits for the owner.

## Document Amendments

- D-1. RFC "Workers": the sandbox (shapes, mounts, masks, variables, seccomp, keyring), the Nix daemon (decisions 10 and 17), the network (pasta's options, the prohibit rules, DNS), nested user namespaces (decision 11), the internal stages, the host's ends and ending, the parent-death signal, the pack deadline (decision 16), the caches, the custom harness (decision 12's departure) and `sandbox_paths` (decisions 13 and 19), the log, no resource limits (decision 14).
- D-2. RFC "The factory directory": `factory.toml`'s `harness`, `sandbox_paths` and `nix_daemon`, and `invalid_sandbox_path`.
- D-3. RFC "The dispatcher" (Cycle 06b's amendment): no deltas, the scan, its codes and bounds; a worker's fault flagged, not waited on; obligation 9 met; the pause list gains `harness_unavailable`.
- D-4. RFC "Safety rails, notices and operating commands": `factory check`'s checks; the log's escapes and cut.
- D-5. CLI contract: `factory check` (its taxonomy row and the counts in Task 7), `factory run`'s refusal and start check, `sandbox_unavailable`, `harness_unavailable`, the events now printed, the internal `--factory-worker` entry.
- D-6. PRD `MH-WORKER-001`: the sandbox mounts no home at all.
- D-7. The skills' `errors-and-exit-codes.md` (both), `docs/research/wave-03-api-audit.md`, AGENTS.md (decision 15).

## Rulings

Each with what it costs if wrong.

- R-1. **The worker's side is an internal entry of `manyhands-cli`.** Cost: a person can type it; it does only what the library does.
- R-2. **New `unsafe` only in `process.rs`**, as Part D lists it. Cost: a dozen lines between `fork` and `exec`, and a few calls; the final review reads them.
- R-3. **`end` is an inherent method of `SandboxRun`**, used by `pack_out`; whichever of 06c and 07 merges second adds the trait's implementation (C06c obligation 1). Cost: a merge of one signature.
- R-4. **No fd-relative traversal of the exchange**: the harness never mounts it, and a stage is complete only when its process 1 is gone. Cost: a flaw leaves Cycle 06b's Known Limit.
- R-5. **The bounds**: 512 MiB per object and 4 GiB in all, inflated, in the writer and the scan. Cost: large generated files are flagged.
- R-6. **A missing `sandbox_paths` entry refuses `factory run`** and fails `factory check`. Cost: a path that appears later needs a restart.
- R-7. **A model with no `model_args` is not passed** (decision 12). Cost: the harness's default model.
- R-8. **`Unused` polls answer `internal_error`.** Cost: none.
- R-9. **The pack's objects are read from the given commits' trees.** Cost: a restored blob is sent again.
- R-10. **DNS through `198.18.0.53`**. Cost: a network routing 198.18.0.0/15 loses that address in a sandbox.
- R-11. **Tests run the worker program as the test binary.** Cost: none beyond the variable.
- R-12. **`factory run` checks the sandbox before the lock.** Cost: none.
- R-13. **`factory check` answers `ok` with its findings as data.** Cost: a script reads `ready`.
- R-14. **The harness mounts the work folder's subfolders, not the folder.** Cost: none.
- R-15. **The log is pumped**: escapes and controls removed, 64 MiB per run. Cost: a thread per pipe; a long log ends early.
- R-16. **The host's own addresses and the metadata addresses are prohibited**, read at each run's start, failing closed. Cost: an address the host gains during a run is reachable until the next run; tailnet and VPN peers stay reachable as any network host does.
- R-17. **The harness's status is pasta's**; `harness_failed` only for a pasta that could not start, a host that could not read its addresses, a mask that refused the stage, or a `launch` that wrote its marker. Cost: a bwrap that cannot set up ends `exited:1`, which Cycle 06c's rails count as a run without progress rather than backing off (Known Limit; Cycle 06c told).
- R-18. **A worker's fault in packing is an empty pack**, refused and flagged. Cost: a disk error inside the worker's own clone is flagged as its fault.
- R-19. **Decision 7 covers a missing program.** Cost: a program that appears later needs a restart.
- R-20. **`factory run`'s sandbox check is injected through `RunEnvironment`.** Cost: none.
- R-21. **Network-dependent behavior is recorded, not committed**, except the probes' attempts at the gateway and the metadata addresses, which assert only that they fail (or, in the weakened sandbox, record whether they reached anything). Cost: DNS and outbound regressions show only in a manual check or Cycle 07b's real run.
- R-22. **`refuse_sandbox_paths` is a new function**, so `read_factory_config` and its callers (an SSH-harness target among them) are unchanged. Cost: none.
- R-23. **A weakened sandbox proves the network, keyring and terminal probes can fail.** Cost: on a machine without a hazard, the row records that it could not show it.
- R-24. **A signal the host sends is never the worker's fault**: `end` during `prepare` ends the run `prepare_failed`, during `pack` `pack_failed` (the dispatcher's `pack_out` packs again), and during the harness the run packs out and ends `exited`, as C06c obligation 1 has it; decision 16's "a signal" is one the host did not send (asked of the owner at approval). Cost: an `end` during `prepare` counts toward Cycle 06c's backoff after two `prepare_failed` ends in a row (C06c obligation 3); a worker cannot make the host send a signal.
- R-25. **The Nix daemon's trust is read once, when `factory run` starts**, so `finished()` never waits on `nix`. Cost: a change to `trusted-users` while the dispatcher runs is not seen until it restarts (Known Limit).
- R-26. **Masks come from a fixed list of names, looked for before each sandbox starts**, not from a walk. Cost: a credential file of another name inside a `sandbox_paths` entry is not masked (Known Limit); a toolchain folder of any size is usable.
- R-27. **No stage inherits the dispatcher's terminal**: standard input `/dev/null`, output and error pipes. Cost: none.

## Unverified

- U-3. **Ubuntu 24.04's runners** may need an AppArmor profile beyond the sysctl; CI skips rather than fails (decision 4).
- U-4. **The parent-death signal follows the spawning thread**: children are spawned only on the dispatcher's thread; Task 6b checks it.
- U-5. **`nix store info --json`'s `trusted`** on Nix 2.34: Task 7 reads it once.
- U-6. **pasta on a host with no route** uses its link-local fallback: Task 6a tries it, or records that it could not.
- U-7. **Finding a stage's processes**: for `prepare` and `pack`, bwrap's `--info-fd` `child-pid` is a host process ID; under pasta it is not (F-15 10), and the harness's process group is found from pasta through the host's `/proc`, with pasta's being reaped as the sign that the sandbox is gone. `--seccomp` takes a classic BPF program from a descriptor (shown by round 3). Task 6a's checkpoint confirms the rest, and may change how the harness's processes are found without changing K-7 or K-8.

U-1 and U-2 were settled by the first review (F-15 3 and 2).

## Design Checkpoint Obligations

Tasks 6a and 6b each start with their table red against a stub, then repeat F-15's experiments as rows or ledger records, and settle U-4, U-6 and U-7. Their checkpoints may change Part D's mechanism; a finding that changes an outcome of K-7 or K-8, or K-2 to K-4, stops for the owner.

## Alternatives Rejected

- **`launch` as bwrap's waiting parent** with `--json-status-fd`: R-17's marker covers `launch`'s own failure, and the log tells the rest.
- **pidfds**: the start time in `/proc/<pid>/stat` tells a reused process ID apart without new `unsafe`.
- **`--as-pid-1`**, **a scanner that allows deltas** (decision 2), **netlink code** (decision 8), **`--disable-userns`** (decision 11), **resource limits now** (decision 14), **`{model}` in `command`** (decision 12), **the Nix daemon by default** (decision 17), **a Known Limit for kernel keys** (decision 18), **unmasked `sandbox_paths`** (decision 19).

## Risks

- The harness reaches the internet and its worker's folders, as the RFC accepts; the guard is the boundary.
- Tools differ across distributions; `factory check` says what is missing.
- A memory-hungry harness shares the dispatcher's cgroup (decision 14).

## Amendments In Execution

Recorded 2026-12-11; the execution ledger holds each with its evidence and cost if wrong.

- A-1 (Part B): the Nix store is bound with `--ro-bind-try`; every mask comes after all `sandbox_paths` entries, so a wider entry cannot uncover an earlier mask.
- A-2 (Part E, K-5): `pack` exits 4, not 1, when it cannot read `in/` or write `out/`.
- A-3 (Part D, U-7): a stage is complete only when its outermost process is a zombie, its group has been killed and no other process has that group, then it is reaped; for `prepare` and `pack`, process 1 (by process ID and start time) is also gone or a zombie. A killed pasta can be reaped while its namespace is still being torn down, so "pasta reaped" alone was not enough.
- A-4 (Part G): the `sandbox` check runs a `Pack`-shaped sandbox (its stage answers 3) rather than a `Prepare`-shaped one running `probe`, since the builder runs a `Prepare` or `Pack` sandbox's own stage.
- Part C (ruling 5-1): `launch` opens the seccomp pipe and the info file wherever they land and rewrites the values after `--seccomp` and `--info-fd`, so it needs no `dup2`.
- Part C (rulings 5-2, 5-3): `config` and `config.worktree` over the scan's size are refused and both are scanned for includes; the `.git` walk's size bound does not apply under `objects/`.
- Part D (rulings 6a-1 to 6a-3, 6a-6, 6a-7): a refusing mask gives a run that ends `prepare_failed`; the info and marker files are removed with `remove_file` only; `pack`'s 1, 4 or 125 is `pack_failed`; the harness's `harness_failed` conditions; process 1 tracked by start time; a failed `/proc` read is not complete; the host's addresses are read in `start`.
- Part D (rulings 6b-1 to 6b-3): a run ended by `pack_out` or the host's drop answers `prepare_failed` or `pack_failed` and starts nothing more; a host-ended harness is `exited` with pasta's status (143, 137); the host never sends pasta a catchable signal (SIGTERM makes pasta exit 0); waits for a run's processes are bounded, and `pack_out` fails rather than pack over live processes.
- Part F (fix wave): with `nix_daemon` false, a `sandbox_paths` entry that is, holds or lies in the Nix daemon's socket folder is refused.
- Part G (fix wave): the probe's inbound wait is a `CheckInput` field (6000 ms in production).
- Part A (ruling 10-3): `scripts/ticket-loop`'s box binds `/dev/net/tun`, so loop sessions can run the sandbox tests (for the owner's approval).
