---
id: 01M9EHD0FNDB2AXT0BD8F6Q0FY
title: 'Wave 07 Cycle 07 Design: Workers In A Sandbox'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07 Design: Workers In A Sandbox

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`). Cycle document: [Cycle 07](../Cycles/wave-07-cycle-07-workers-sandbox.md). Plan: [Cycle 07 implementation plan](2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

Status: **draft**, revision 2, 2026-12-10. Revision 1 had three independent reviews (source and feasibility, contract and consistency, adversarial); revision 2 answers them and the owner's decisions 10 to 15, and has not been independently reviewed. Not approved. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-15 are built: a sandbox builder, the worker's side run as an internal stage of `manyhands-cli`, a worker host behind Cycle 06b's `WorkerHost`, a pack format with no deltas and its scan, the new `factory.toml` keys, `factory check`, and `factory run` given its host. The Cycle document governs where the two differ. The changes to existing commands are the ones the Cycle document lists.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" its Product-Owner Decisions; "C06b K-n" and "C06b obligation" are Wave 07 Cycle 06b's, "C06 obligation" Cycle 06's, "C06c obligation n" those Cycle 06c's planning recorded on this ticket on 2026-12-10.
- "F-n" is a Baseline Fact below, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading and the experiments could not settle.
- Paths are relative to the repository root. Line numbers are at `db157c91` (the ticket branch after merging `origin/main` `c21a5394`); Task 0 checks them again.
- "Counts at the merge": a count this Cycle changes (verbs, result codes, problem codes, pause reasons, schema data roots, refusal codes) is stated as main has it at `c21a5394` and grows by what this Cycle adds; if Cycle 06c merges first, Task 0 or the next merge recomputes each from main, and the documents' numbers follow.
- "The experiments" are the commands run on the planning machine on 2026-12-09 and 2026-12-10 with bubblewrap 0.12.0 and pasta from nixpkgs `passt` 2026_07_16.090d739, NixOS 26.11, kernel 6.18.59, by the planner and by the reviewers; their transcripts are in the planning session's scratch (`review1-source.md`, `review1-adversarial.md`), and Tasks 6a and 6b repeat each as a test row or a ledger record.

## Baseline Facts

F-1. **The host interface.** `src/factory/worker.rs`: `RunRequest { run, worker, identity, folders, ticket, primary, prompt }` (`:47-63`, `Clone, Debug`), `HarnessInvocation` (`:99-112`), `HarnessEnd { Exited(i32), Failed }` (`:114-121`), `trait Harness` (`:123-127`), `HostFailure { PrepareFailed, HarnessFailed, PackFailed, NotThisRun }` with `code()` (`:129-153`), `RunEnd { Exited(i32), Failed(HostFailure) }` (`:163-172`; `Exited` is "after the host packed the results out"), `trait WorkerRun { fn finished(&mut self) -> Option<RunEnd>; }` (`:174-179`; "Once there is an end, every asking answers the same one"), `trait WorkerHost { fn start(..) -> Result<Box<dyn WorkerRun>, HostFailure>; fn pack_out(..) -> Result<(), HostFailure>; }` (`:181-188`). Only test hosts implement them (`:1-18`; `TestHost`, `SlowHost`, `FakeHarness` at `:406-557`, under `cfg(test)`). The dispatcher treats a `pack_failed` as a wait and asks again at every tick (`src/factory/run/after.rs:119-134, 347-386`).

F-2. **The worker's side.** `prepare_worker` (`worker.rs:201`) removes `out/run`, empties `workers/<worker>` except the real folders `build` and `cache` (`KEPT`, `:41`; `empty_work`, `:353`), makes `workers/<worker>/repo` from `in/pack` (`index_pack`, `:371`), sets the refs of `in/refs`, checks out the primary, opens `RepositoryService::open_at(workers/<worker>/data)`, sets the worker's identity, enables the clone with publication off, materializes the ticket's worktree and last writes `out/run`. `pack_worker` (`:278`) answers `NotThisRun` unless `out/run` names the run, collects every local branch with `peel_to_commit` (`:307`), walks them hiding the given refs and writes `out/pack` with libgit2's `PackBuilder` (`:313-334`), then `out/refs` (`:341`), through `create_fresh` (`:391`). Neither reads the working directory or an environment variable; both are library-only (nothing in `src/bin` calls them).

F-3. **libgit2 always writes deltas.** git2 0.20.4's `PackBuilder` has no delta, window or depth setting; libgit2 1.9.7 fixes the window and depth (`pack-objects.h:23-24`), takes objects of 50 bytes or more as candidates and writes every delta as `REF_DELTA` (`pack-objects.c:341, 357-359, 1361`). Its indexer accepts `OFS_DELTA`, `REF_DELTA` and thin packs (`indexer.c`, `fix_thin_pack`).

F-4. **The exchange.** `src/factory/exchange.rs`: `WorkerFolders { input, output, work }` (`:35-42`); `ExchangeBounds { ref_bytes, ref_lines, pack_bytes, pack_objects }`, defaults 1 MiB, 10,000, 1 GiB, 1,000,000 (`:47-68`); `ExchangeRefusal` (`:90`) with eight codes (`:113-122`); `read_returned` (`:367`) opens each file with `O_NOFOLLOW | O_NONBLOCK`, checks it by `fstat`, checks the pack's length and 12-byte header (`:382`); `index_returned` (`:531`) streams the pack into `odb.packwriter()` (`:567`), classing libgit2's `Os`, `NoMemory`, `Filesystem` and `Thread` errors as `Local` (a wait) and others as `PackRefused` (`:593`). A refusal flags with rule `exchange` (`run/after.rs:433-450`). `prepare_folders` (`:218`) makes the exchange and worker folders with mode 0700 and refuses a link or a folder its group or others can access (`private_folder`, `:252-267`); `holding` waits while it refuses (`run.rs:1430-1436`). `exchange_tests.rs` builds packs with libgit2's builder (`pack_of`, `:46`), pins the bounds in a full literal (`BOUNDS`, `:177`) and the refusals in `refusal_rows` (`:250`), among them "a corrupt body" and "a truncated pack", both expecting `pack_refused`.

F-5. **The run's request** is built in `started` (`src/factory/run.rs:1488`): the agent's definition from the serving set (`:1496-1503`), the request at `:1517-1525`, the prompt rendered with the host's worktree path (`:1532-1540`), then `env.host.start` (`:1543`). `request_of` (`run/after.rs:46-56`) builds the same fields with an empty prompt. `AgentDefinition { name, harness: String, model: Option<String>, .. }` (`src/factory/agent.rs:20`); `harness` matches `^[a-z][a-z0-9-]{0,63}$` (`:241`). Every agent the factory's tests define has `harness: claude` (`dispatcher_tests.rs:57`, `choose_tests.rs:219` and others), and the tests' `World` writes a `factory.toml` with no harness (`dispatcher_tests.rs:433-449`).

F-6. **The dispatcher and its host.** `Dispatcher::with_host(self, host, publisher)` (`src/factory/dispatcher.rs:1095`), whose publisher serves its polls in place of the `Polls` given to `new` (`:1578-1581`); runs happen only when `hosted` (`:1157`). Live runs are in memory (`live`, `:1042`); `wait` (`:1995`) asks each live run `finished()` once a second; a stop with a run at `running` sets `draining` (`:2109`). `trait Polls { fn poll(&mut self, root, request) -> ResultCode; }` (`:54-56`); `ServicePolls` (`:61`) is both a `Polls` and a `Publisher` and borrows the session's credentials mutably. The clock is `DispatcherOptions::clock: Arc<dyn Clock>` (`:409`; the trait at `src/repository/mutation/mod.rs:395`). The pause is computed in `assemble` (`:319`), which the tick and `factory status` both reach.

F-7. **`factory run` in the CLI.** `answer_run` (`src/bin/manyhands-cli/dispatcher.rs:497`) refuses more than one of its three options, answers `command_unavailable` for `--once` and `--until-idle` (`:526-536`), checks the directory, `factory.toml`, the folders, the lock and the store, and calls `Dispatcher::new(.., &mut polls, ..)` (`:596`) with no host. `factory_run` (`:617`) answers `platform_unsupported` off Linux first. Every answer before `started` carries `factory_run`'s data. Its tests run it through `run_with` and a `RunEnvironment` (`src/bin/manyhands-cli/dispatcher_tests.rs:851`), whose sleeper panics if called; `run_answers_factory_running_for_a_held_lock_and_invalid_path_for_a_fifo` (`:1088`) and `an_interrupt_stops_a_run_after_its_first_tick` (`:1218`) run without `--dry-run`.

F-8. **`factory.toml`.** `src/factory/config.rs`, parsed with `toml_edit`: `FactoryConfig` (`:61`); the top-level keys at `:281-290`, any other an `unknown_key`; `[agents.<agent>]` takes only `workers` (`:547`). `ConfigProblemCode::ALL` (`:95-140`, twenty) is pinned against three schemas by `tests/read_contract.rs:859-878`. `parse_factory_config(text)` has no factory directory; `read_factory_config` reads the file from the directory. `CONFIG_TEMPLATE` (`:37-57`) is pinned byte for byte by `setup_tests.rs:478, 499` and `tests/cli/factory.rs:2336`, and `the_settings_parse` (`config_tests.rs:50`) checks that uncommenting it gives a valid file; `FactoryConfig` literals are at `config_tests.rs:70, 94`. A missing file is the problem `missing_file`.

F-9. **Pauses.** `PauseReason::ALL` (`src/factory/pause.rs:54-69`, eleven, `as_str`) is pinned against `schemas/v1/factory_status.schema.json` by `tests/read_contract.rs:900`; `serving(&PauseInput)` (`:162`) decides them, per agent at `:252-272`; `PauseInput` (`:129-138`) is built at `dispatcher.rs:319` and in `pause_tests.rs:156`; `skips_and_pauses` (`pause_tests.rs:274`) is its table.

F-10. **Result codes and the verb catalog.** Every code is an entry of `result_codes!` (`src/results.rs:527-560`), the factory's last (`:719-721`). The only exhaustive `match` over `ResultCode` outside the macro is `recovery()` (`src/repository/mutation/outcome.rs:789`). A new code is pinned by `src/results_tests.rs` (`DESIGN_CODES`, the ordered messages), `tests/mutation_contract.rs` (`every_result_code_has_a_golden_or_a_reason_no_fixture_can_produce_it`, `:2045`, with `CODES_NO_FIXTURE_CAN_PRODUCE`, `:1915`, and `CODES_NO_MUTATION_GOLDEN_HAS`, `:1985`), the `code` enums of `schemas/v1/envelope.schema.json` and `request.schema.json` (`tests/read_contract.rs:1304, 1572`), both copies of the overview skill's `errors-and-exit-codes.md`, `docs/research/wave-03-api-audit.md` and the CLI contract (`:1173`). A new verb is a `CommandSpec` in `COMMANDS` (`src/bin/manyhands-cli/catalog.rs:424`; the factory's at `:1515-1560`) and an arm of `dispatch()` (`dispatch.rs:592`), and is pinned by `tests/cli/inventory.rs` (the count at `:516`, `NO_INPUT` at `:35`, `DATA` at `:123`, and `rfc_commands()` at `:462`, which reads the CLI contract's taxonomy table), `catalog_tests.rs` (`:132-137`, `:182`), `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt`, `tests/cli/factory.rs` (`factory_verbs_refuse_repo`, `:2261`; the off-Linux test near `:2455`), and, for a new schema, `DATA_ROOTS` (`tests/mutation_contract.rs:1705`), `CLI_CASES` (`tests/support/cli.rs:236`) and `contract_enumerations()` (`tests/read_contract.rs:730`). `CliEnv` always sets `MANYHANDS_FACTORY_DIR` (`tests/support/cli.rs:104-110`).

F-11. **No hidden verb.** `main` (`src/bin/manyhands-cli.rs:75-79`) parses every argument list with the clap tree built from `COMMANDS`.

F-12. **Processes and `unsafe` today.** The only production child is the notice command (`src/factory/notice.rs:157-216`: `env_clear()`, an allow-list, `try_wait` through the injected sleeper, `kill` of the direct child). Tests run a child by executing the test binary with `--exact <test>` and a marker variable (`src/repository/local_sync/run_tests.rs:562-565, 632`; `src/factory/lock_tests.rs:58-66`, which checks the child reported "1 passed"); libtest writes `running 1 test` to stdout before the test runs, and takes arguments after `--` as more filters. The crate has `unsafe` blocks already (`src/runtime.rs:29`, `src/bin/manyhands-cli.rs:91`, `src/bin/manyhands-cli/interrupt.rs:69, 87`, `src/startup_reporting.rs:65`, `src/drafts/protect/windows.rs`, `tests/support/cli.rs:75-86`), and none of `pre_exec`, `process_group`, `prctl`, `killpg` or `keyctl`. `libc` 0.2.189 is a direct dependency; `flate2` 1.1.10 (with `miniz_oxide` and, under `--all-features`, `zlib-rs`) and `sha1` 0.11.0 are in `Cargo.lock` transitively; adding both with default features changes only the root package's dependency list.

F-13. **Logs.** Only `notices.log` (`dispatcher.rs:1948`, mode 0600) is written under `logs/`, which `factory setup` makes 0700 (`setup.rs:242`).

F-14. **The tools.** bubblewrap is on the planning machine's `PATH` only through the Claude Code and Codex wrappers; pasta is in neither Devenv nor the system profile (nixpkgs `passt`, whose `pasta` is a link to `passt`, which behaves as pasta only when called by that name); `ip` is in the system profile. `.github/workflows/build.yml` installs neither on Linux (`:37-53`) and runs the tests at `:117`. The Nix daemon's socket (`/nix/var/nix/daemon-socket/socket`, mode 0666) is reachable through a read-only bind, and `/etc/nix/nix.conf:21` lists the operator in `trusted-users`, which the Nix manual says is root-equivalent.

F-15. **The experiments**, each with `pasta --config-net --quiet` around `bwrap`:

1. With pasta's defaults a TCP listener on the host's `127.0.0.1` is reachable inside at `127.0.0.1` (`-T auto`) and at the gateway (mapped to the host); and a listener inside on `0.0.0.0` is bound by pasta on the host (`-t auto`, `-u auto`). `-T none -U none -t none -u none --no-map-gw` closes all four. Outbound TCP and DNS still work.
2. pasta refuses no destination. A host listener on `0.0.0.0` answers inside at the host's other addresses (`docker0`, `tailscale0`, IPv4 and IPv6), and a TCP connection to the host's `fe80::` address goes out. pasta copies the host's routes, so a `/32` route to `169.254.169.254` beats a `/16` blackhole route; `ip rule add to 169.254.0.0/16 prohibit` and `ip -6 rule add to fe80::/10 prohibit`, added by pasta's root before bwrap starts, make those connections fail at once with `EACCES`, and IPv6 still works. bwrap started with `--unshare-user --uid --gid --cap-drop ALL` runs as the operator's uid with no capabilities and cannot remove a rule or route; without them it keeps pasta's root's capabilities.
3. `--dns-forward 198.18.0.53` with a sandbox `resolv.conf` of `nameserver 198.18.0.53` resolves names through the host's first nameserver, with the rules in place. bwrap refuses to bind onto a symbolic link ("Can't mount on symlink destination"); binding the file at the link's target under a private `/run` works.
4. SIGTERM to pasta, to the outer bwrap or to bwrap's process 1 does not reach the harness; SIGTERM to the process group of bwrap's process 1 (the session `--new-session` makes) does. SIGKILL to pasta ends every process of the sandbox, about a millisecond after `waitpid` of pasta returns. pasta exits with its command's status, so a harness that SIGTERM ends shows as 143, SIGKILL as 137, and a bwrap that cannot start its command, as 1.
5. When the process that started pasta is killed, the sandbox keeps running, unless pasta has a parent-death signal of SIGKILL; then nothing is left. `process_group(0)` on pasta keeps a terminal's Ctrl-C from it.
6. pasta closes inherited descriptors beyond the standard three. bwrap's process 1 is the child of pasta's child, as `/proc/<pid>/task/<pid>/children` lists it.
7. A key added to the dispatcher's session keyring is readable inside with `keyctl`. A harness can make a nested user namespace (`unshare -Urn`) unless bwrap has `--disable-userns`. A harness can `chmod` a bind-mounted folder's root, and `go mod download` leaves read-only folders, which a later removal cannot delete without first making them writable.
8. A Rust test binary runs in a root that holds only the system folders, `/nix` and the binary, after `--clearenv`.

## Part A: The Tools, Devenv, CI And The Test Gate (K-1, K-15)

`src/factory/sandbox.rs` has `Tools { bwrap, pasta, ip }` and `Tools::find(path: &OsStr) -> Result<Tools, MissingTool>`: for each name, in the order `bwrap`, `pasta`, `ip`, the first entry of `PATH` that is absolute and holds an executable regular file of that name, following links to check it but keeping the path as found (pasta must be called by that name, F-14). `factory run` and `factory check` call it once with the process's `PATH`.

`devenv.nix`'s `packages` gain `bubblewrap`, `passt` and `iproute2` from the same `pkgs`, so `devenv.lock` does not change; `env.MANYHANDS_REQUIRE_SANDBOX = "1"`. The Build workflow's Linux step installs `bubblewrap passt iproute2`, and a following Linux step runs `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` when that key exists. CI does not set the variable (decision 4: required locally), so a Linux runner where the sandbox cannot start skips those tests with a line, and a failure to start shows only in that line (U-3). AGENTS.md's Development section gains one sentence (decision 15): the fast tier's sandbox tests need Devenv's bubblewrap, passt and iproute2 and unprivileged user namespaces, and fail rather than skip under Devenv.

`src/factory/sandbox_support.rs` (`cfg(test)`) gives `sandbox_or_skip(test: &str) -> Option<SandboxKit>`: the tools found on the test process's `PATH` and `host::sandbox_starts` passing with test settings (no Nix daemon, no `sandbox_paths`): a `Prepare`-shaped and a `Harness`-shaped scratch sandbox each run the `probe` stage with no targets and exit 0 (Task 1 uses a bare `bwrap --unshare-all --ro-bind / / true` until Task 6a gives `sandbox_starts`), or else, when `MANYHANDS_REQUIRE_SANDBOX` is `1`, a panic naming what failed, and otherwise `None` after printing `skipped <test>: <reason>` with `eprintln!`. libtest hides that line for a passing test, so the local gate's proof that nothing skipped is the variable: under Devenv a skip is a panic.

## Part B: The Sandbox Builder (K-2, K-3, K-4)

`sandbox.rs` builds argument lists and environments; it starts nothing, and its tests need no tools.

```rust
pub enum Shape { Prepare, Harness, Pack }

pub struct SandboxSpec<'a> {
    pub shape: Shape,
    pub tools: &'a Tools,
    pub program: &'a WorkerProgram,              // Part C
    pub folders: &'a WorkerFolders,              // the run's, or a check's scratch folders (Part G)
    pub read_only: &'a [PathBuf],                // sandbox_paths, canonical (Part F)
    pub nix_daemon: bool,                        // decision 10 (Part D)
    pub resolv_conf: Option<&'a ResolvMount>,    // Harness only
    pub blocked: &'a [IpNet],                    // the addresses the net stage prohibits (K-4)
    pub worktree: Option<&'a Path>,              // Harness only: its working directory
    pub uid: u32,
    pub gid: u32,
    pub passed: &'a [(OsString, OsString)],      // K-3's passed variables, as the dispatcher has them
}

pub struct ResolvMount { pub source: PathBuf, pub target: PathBuf }
pub struct SandboxCommand { pub program: PathBuf, pub args: Vec<OsString>, pub env: Vec<(OsString, OsString)> }

pub fn command(spec: &SandboxSpec, inner: &[OsString]) -> SandboxCommand;
```

`command` answers the program to start, its arguments and the environment that program itself runs with (pasta's and the `net` stage's: K-3's passed variables only; bwrap's own is irrelevant after `--clearenv`). For `Prepare` and `Pack` it is bwrap; for `Harness` it is pasta, `--config-net --quiet -t none -u none -T none -U none --no-map-gw --dns-forward 198.18.0.53 --`, then the worker program's `net` stage with its arguments (Part C), which executes bwrap. The bwrap arguments, in order:

1. `--die-with-parent --new-session --unshare-user --uid <uid> --gid <gid> --cap-drop ALL --unshare-pid --unshare-ipc --unshare-uts --unshare-cgroup-try`, and `--unshare-net` for `Prepare` and `Pack`.
2. `--clearenv`, then one `--setenv` for each variable of K-3, in K-3's order.
3. `--ro-bind-try` of `/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64` and `/etc`; `--ro-bind /nix/store /nix/store` and `--ro-bind-try /nix/var/nix/profiles /nix/var/nix/profiles` when `/nix/store` exists; `--ro-bind /nix/var/nix/daemon-socket /nix/var/nix/daemon-socket` only when `nix_daemon` (decision 10); `--proc /proc`; `--dev /dev`; `--tmpfs /tmp`; `--tmpfs /run`; `--ro-bind-try /run/current-system /run/current-system`; `--perms 0700 --dir /run/user/<uid>`; `--ro-bind <program> /run/manyhands/bin/manyhands-cli`; one `--ro-bind <path> <path>` for each `read_only` entry.
4. By shape, each at the path it has outside: `Prepare`: `--bind <work>`, `--ro-bind <input>`, `--bind <output>`. `Harness`: `--bind` of `<work>/repo`, `<work>/data`, `<work>/home`, `<work>/build` and `<work>/cache` (never `<work>` itself, so the harness cannot change the folder the dispatcher checks, R-14), and the resolv.conf: `--ro-bind <source> <target>`, where `target` is `/etc/resolv.conf` resolved through its links (a target under `/run` or `/tmp`, private in the sandbox, is bound there; F-15 3). `Pack`: `--ro-bind <work>`, `--ro-bind <input>`, `--bind <output>`.
5. `--chdir`: the worktree for `Harness`, `<work>` otherwise.
6. `--`, then `inner`.

Nothing else is mounted: not the operator's home (only the paths bwrap makes for the binds under it), not the factory directory, `store.sqlite3`, `data/`, `clones/`, `logins/`, `logs/` or `exchange/` beyond a shape's own folders, not another worker's folders, and no exchange folder in the `Harness` shape (C06b obligation: the harness cannot write `out/run`).

**The `net` stage** (Part C) runs in pasta's namespaces as pasta's root, outside bwrap, and before executing bwrap adds, with `ip`, a `prohibit` rule (priority 100) for each of `blocked`: `169.254.0.0/16`, `fe80::/10` and `fd00:ec2::254/128` always, and each address of the host's interfaces except loopback ones, which the host reads before the run with `ip -j addr show` (decision 8 and RFC decision 19; R-16). A rule that fails ends the stage with status 125 and bwrap never starts.

**K-3's variables.** Passed from the dispatcher's environment when set: `PATH` (with `/run/manyhands/bin:` put first and every relative entry dropped), `LANG`, `LANGUAGE`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES`, `TZ`, `TZDIR`, `LOCALE_ARCHIVE`, `SSL_CERT_FILE`, `NIX_SSL_CERT_FILE`, `NIX_PATH`, `USER` and `LOGNAME`; `NIX_REMOTE=daemon` only when `nix_daemon`. Set: `HOME=<work>/home`, `TMPDIR=/tmp`, `XDG_RUNTIME_DIR=/run/user/<uid>`, `MANYHANDS_DATA_DIR=<work>/data`, `CARGO_HOME=<work>/cache/cargo`, `CARGO_TARGET_DIR=<work>/build/cargo`, `XDG_CACHE_HOME=<work>/cache/xdg`, `npm_config_cache=<work>/cache/npm` and `NO_COLOR=1`; in tests, the worker program's `extra` after them. Every other variable is absent; the list of names a probe checks absent is a `const` beside it: `SSH_AUTH_SOCK`, `MANYHANDS_FACTORY_DIR` (C06 obligation), `MANYHANDS_DATA_DIR`'s host value, `DBUS_SESSION_BUS_ADDRESS`, `DISPLAY`, `WAYLAND_DISPLAY`, `GH_TOKEN`, `GITHUB_TOKEN`, `GIT_ASKPASS`, `SSH_ASKPASS` and `XAUTHORITY`.

## Part C: The Worker's Side In The Sandbox (K-5, K-6)

**The internal entry.** `main` in `src/bin/manyhands-cli.rs` checks, before `parse::parse`, whether its first argument is exactly `--factory-worker`; if so it calls `manyhands::factory::run_stage(&args[2..], &mut stdin, &mut stdout)` and exits with its status. Nothing joins the catalog, help, the inventory or the contract's taxonomy (R-1). `src/factory/stage.rs`, compiled everywhere:

```rust
pub fn run_stage(args: &[OsString], input: &mut dyn Read, output: &mut dyn Write) -> i32;
```

| Stage (`args[0]`) | Reads | Does | Exit |
| --- | --- | --- | --- |
| `prepare` | a `WorkerRequest` as one JSON object on stdin | K-6, then `prepare_worker` | 0; 1 on failure |
| `pack` | a `WorkerRequest` | `pack_worker` (Part E) | 0; 3 for `NotThisRun`; 1 when it cannot read `in/` or write `out/` |
| `probe` | a `ProbeTargets` (Part G) | the probes | 0, with the `ProbeReport` as the last line of stdout; 1 on a malformed input |
| `net` | `args[1..]`: `<ip>`, the prohibited addresses, `--`, then bwrap and its arguments | Part B's rules, then executes bwrap | bwrap's, or 125 when a rule fails |
| any other, or none | | | 2 |

Every stage exits 2 off Linux. A stage writes to stderr only one line naming a failure. `WorkerRequest` is a private serde struct holding every `RunRequest` field and the exchange's `pack_bytes` bound (Part E), built by `From<&RunRequest>` and turned back with `TryFrom`.

**The worker program.** `WorkerProgram { path: PathBuf, prefix: Vec<OsString>, selector: StageSelector, extra: Vec<(OsString, OsString)> }`. In production `selector` is `Arguments`: the program is `std::env::current_exe()`, read once when `factory run` starts, the prefix `["--factory-worker"]`, and the stage and its arguments follow. Under `cfg(test)` only, `Variable`: the program is the test binary, the prefix `--exact factory::stage_tests::worker_child --nocapture`, the stage and its arguments travel as one JSON array in `MANYHANDS_TEST_WORKER_ARGS`, set with `--setenv` inside bwrap and in the environment of pasta's command for `net` (R-11). `worker_child` returns at once unless that variable is set; otherwise it calls `run_stage` and ends the process with `std::process::exit` and the stage's status, so libtest's own lines precede the report and nothing follows it.

**K-6, before each run, in the `prepare` stage.** First make every folder under `<work>` owner-writable and owner-searchable, walking without following links (F-15 7). Then, for each of `build`, `cache`, `cache/cargo`, `cache/xdg`, `cache/npm` and `build/cargo`: if it is anything but a real folder (a link, a file), remove it as what it is and make the folder. Then remove from `cache/cargo` the entries `config`, `config.toml`, `credentials` and `credentials.toml`, and from `cache/npm` the entry `.npmrc` (decision 5; npm's user configuration is `$HOME/.npmrc`, which the next step empties), each as what it is (a link as a link, a folder with its contents), ignoring one that is missing. Then `prepare_worker` empties the rest of `<work>` except `build` and `cache` as today, and makes `home`, `repo`'s parent and `data` as it needs. A step that fails fails the stage (`prepare_failed`).

## Part D: The Host (K-7, K-8, K-10)

`src/factory/host.rs`, with its process calls in `src/factory/process.rs` (Linux; the types compile everywhere, and `start` answers `HarnessFailed` off Linux, Cycle 06b's R-28):

```rust
pub struct SandboxSettings {
    pub directory: PathBuf,
    pub tools: Tools,
    pub program: WorkerProgram,
    pub harnesses: BTreeMap<String, HarnessSpec>,   // Part F
    pub read_only: Vec<PathBuf>,                    // canonical
    pub nix_daemon: bool,                           // decision 10, decided by the CLI (Part H)
    pub uid: u32, pub gid: u32,                     // from the metadata of /proc/self
    pub passed: Vec<(OsString, OsString)>,
    pub clock: Arc<dyn Clock>,
    pub sleep: Box<dyn FnMut(Duration)>,            // the waits of Part D, injected
}

pub struct SandboxHost { settings: SandboxSettings, live: Rc<RefCell<BTreeMap<String, Live>>> }
struct Live { request: RunRequest, stage: Stage, child: Option<Child>, init: Option<u32>, status: Option<i32>, kill_at: Option<OffsetDateTime>, log: Option<Log>, ended: Option<RunEnd> }
pub struct SandboxRun { worker: String, live: Rc<RefCell<BTreeMap<String, Live>>> }
impl WorkerHost for SandboxHost { .. }
impl WorkerRun for SandboxRun { .. }
impl SandboxRun { pub fn end(&mut self, grace: Duration) { .. } }
impl Drop for SandboxHost { /* SIGKILL and reap every live child */ }
```

**`process.rs`** holds the crate's new `unsafe`, and only it (R-2): `spawn(command, stdin, stdout, stderr) -> io::Result<Child>`, which sets `CommandExt::process_group(0)` and a `pre_exec` closure that calls `prctl(PR_SET_PDEATHSIG, SIGKILL)`, exits at once if `getppid()` is no longer the dispatcher's process ID, and joins a new anonymous session keyring (`keyctl(KEYCTL_JOIN_SESSION_KEYRING, NULL)`, F-15 7); `signal_group(pgid, signal)` and `signal_process(pid, signal)` over `libc::kill`. Children are spawned only from `start`, `finished`, `end` and `pack_out`, which the dispatcher calls on its own thread, so the parent-death signal follows the process (U-4).

**The stages.** `start(request)`: answer `HarnessFailed` when `request.harness` is not a harness of the settings (the pause of Part F keeps that from happening); otherwise open the run's log (K-10), spawn the `prepare` sandbox with the request on stdin (written in full, then closed; the request is a few kilobytes), and keep `Live`. Nothing blocks. `finished()` advances the worker's `Live` by `try_wait`:

| Stage | The child | Next |
| --- | --- | --- |
| Preparing | exits 0 | write `exchange/<worker>/resolv.conf` (mode 0600) and spawn the harness's sandbox with the expanded command (Part F); Running |
| Preparing | anything else | end `Failed(PrepareFailed)` |
| Preparing | the spawn of the harness fails (`E2BIG` for an oversized prompt among them) | end `Failed(HarnessFailed)` |
| Running | pasta exits 125 | end `Failed(HarnessFailed)` (the `net` stage's rules) |
| Running | pasta exits with any other status `s`, or a signal | keep `s` (a signal as 128 plus its number); spawn the `pack` sandbox; Packing |
| Packing | exits 0 | end `Exited(s)` |
| Packing | exits 3 | end `Failed(NotThisRun)` |
| Packing | anything else | end `Failed(PackFailed)` |

A harness that a signal ended, a harness program that does not exist in the sandbox, and a bwrap that cannot set the sandbox up all end `exited` with the status pasta reports (143, 127 or 1 and the like), with bwrap's message in the log (R-17). Before reporting an end, and before spawning `pack` after the harness, the host waits until the stage's process 1 is gone (Part D, "Waiting"). Once ended, `finished()` answers the same end for ever.

**Ending a run.** `SandboxRun::end(grace)` (C06c obligation 1; R-3): while Preparing or Packing, SIGKILL the stage's bwrap and wait for it (below); the run then ends as the table says. While Running: find bwrap's process 1 as the only child of pasta's only child, read from `/proc/<pid>/task/<pid>/children` (no field of `/proc/<pid>/stat` is parsed, F-15 6); if found, send SIGTERM to its process group and set `kill_at = now + grace` from the settings' clock; if not found, SIGKILL pasta at once. At the first `finished()` at or after `kill_at` with pasta still there, SIGKILL pasta. A second `end` changes nothing. `pack_out` uses it (below), so it is production code before Cycle 06c merges.

**`pack_out(request)`.** When the worker has a live run, `end(Duration::ZERO)` it and wait until its stage is gone (C06b obligation). Then spawn the `pack` sandbox and wait: 0 is `Ok(())`, 3 `NotThisRun`, anything else `PackFailed`. It blocks, as C06b's interface has it; the `pack` stage's own bound (Part E) limits what it writes.

**Waiting.** After a stage's outermost process is reaped, its other processes can still be dying for a moment (F-15 4). The host keeps the stage's process 1 ID (found when the stage starts, as above) and, before it reports an end or starts the next stage, waits through the injected sleeper, in 10 ms steps up to 5 seconds, until `/proc/<init>` no longer exists; at 5 seconds it ends the run `Failed(PackFailed)` for a `pack` stage, or `Failed(HarnessFailed)` otherwise, and tells nothing more. A process ID reused within that window is a Known Limit.

**What outlives a run.** Nothing: the parent-death signal ends a sandbox whose dispatcher dies; `--die-with-parent` and `--unshare-pid` end every process inside with bwrap; a run reports its end only after its `pack` stage and its process 1 are gone; and `Drop` kills and reaps every live child. The harness never has an exchange mount, and only `prepare` and `pack`, this program's own code, write `exchange/<worker>/out`. That meets C06b's second obligation without fd-relative traversal (R-4).

**The run's log** (K-10). `logs/run-<run>.log`, created with `O_NOFOLLOW | O_CREAT | O_APPEND` and mode 0600 when `start` begins, before `prepare` is spawned. Each stage's stdout (except the probe's) and stderr go to a pipe, and a pump thread of the host copies each pipe into the log, removing terminal escape sequences (CSI, OSC and other `ESC` sequences) and control characters other than newline and tab (RFC "Logs and views"), and stops writing at 64 MiB for the run, after which it writes one line saying the log was cut and drains the pipe (R-15). The harness writes only into its pipe, so it cannot rewrite, truncate or change the mode of the log. pasta's, the `net` stage's and bwrap's own messages share the harness's pipe. A stage's stdin is its request (`prepare`, `pack`) or `/dev/null` (the harness).

## Part E: The Returned Pack (K-9)

`src/factory/pack.rs`, compiled everywhere:

- `objects_to_return(clone: &Repository, tips: &[(String, Oid)], given: &[Oid]) -> Result<Vec<Oid>, git2::Error>`: for each tip that is a commit, the commits a revwalk from it reaches with every `given` hidden; each followed by the trees and blobs of its tree that are not among the trees and blobs of the given commits' trees (read once into a set; a subtree in the set is skipped with everything under it); a tip that is not a commit contributes only its own object. Gitlinks are skipped; annotated tags are never returned. Each object once.
- `write_pack(clone: &Repository, objects: &[Oid], out: impl Write, limit: u64) -> Result<(), PackError>`: a version 2 pack of whole objects in the given order (the type and inflated size in each entry's header, the content deflated with `flate2`'s zlib encoder at its default level), with the SHA-1 of everything before it as the trailer (`sha1`, decision 9). It stops with `PackError::TooLarge` once it has written more than `limit` bytes.
- `scan_pack(reader: &mut impl Read, length: u64, header: &[u8; 12], bounds: &ExchangeBounds) -> Result<(), ExchangeRefusal>`: reads from offset 12 through a buffered reader; for each of the header's count of entries reads the type and size header (at most 10 bytes, else `pack_malformed`), refuses types 6 and 7 with `pack_delta` and any type outside 1 to 4 with `pack_malformed`, a declared size over `object_bytes` with `object_too_large`, and inflates the entry with `flate2::Decompress` while counting, refusing output beyond the declared size, a stream that ends short of it or fails, with `pack_malformed`; it adds each size to a total and refuses a total over `inflated_bytes` with `inflated_too_large`. Exactly 20 bytes must then remain; otherwise `pack_malformed`. It holds one input and one output buffer, never an object.

`pack_worker` lists every local branch with its direct target (no `peel_to_commit`), writes `out/pack` with `objects_to_return` and `write_pack` under the request's `pack_bytes` bound, then `out/refs` with each branch and its target. A branch whose target is not a commit is returned as it is, for the guard to judge. When the clone itself cannot be read (an object that cannot be read, a branch that cannot be listed), or the pack passes the bound, `pack_worker` writes `out/refs` as far as it got and an empty `out/pack`, and exits 0: the dispatcher's reading refuses it (`pack_malformed` or `too_large`) and flags the ticket, so a worker's fault is never a `pack_failed` wait (F-1; R-18). Only a failure to read `in/` or to write `out/` is `pack_failed`.

`read_returned` calls `scan_pack` on the open descriptor after the header's checks, then seeks back to 12 for `index_returned`, so a refusal is a reading's refusal, flagged as Cycle 06b's are. `ExchangeBounds` gains `object_bytes` (512 MiB) and `inflated_bytes` (4 GiB) (R-5). `ExchangeRefusal` gains `PackDelta` (`pack_delta`), `ObjectTooLarge` (`object_too_large`) and `InflatedTooLarge` (`inflated_too_large`). `flate2` and `sha1` become direct dependencies with default features at the versions `Cargo.lock` holds.

## Part F: `factory.toml`, The Run Request And The Pause (K-11, K-12)

`FactoryConfig` gains `harnesses: Vec<HarnessSpec>` (file order) and `sandbox_paths: Vec<PathBuf>`. The template gains, before its first table header so that `the_settings_parse` still parses it uncommented:

```toml
## Extra read-only paths the sandbox mounts, each at the same path inside.
# sandbox_paths = ["/opt/toolchains"]
```

and, after the agents:

```toml
## A harness of your own: the command, with {prompt} and {worktree}; and,
## optionally, the arguments that name the model, put after the program.
# [harness.my-tool]
# command = ["my-tool", "run", "--dir", "{worktree}", "{prompt}"]
# model_args = ["--model", "{model}"]
```

`HarnessSpec { name, command: Vec<String>, model_args: Vec<String> }` (decision 12). Problems, each with its key (`harness.<name>[.<key>]`, `sandbox_paths`): a name not matching the agent definitions' pattern is `invalid_name`; a `harness` that is not a table of tables, or a `command` or `model_args` that is not an array of strings, is `wrong_type`; no `command` is `missing_key`; an empty `command` is `empty_list`; an argument that is empty or holds a NUL or other control character, a `{...}` other than `{prompt}` and `{worktree}` in `command` or other than `{model}` in `model_args`, or no argument of `command` holding `{prompt}`, is `invalid_command`; another key is `unknown_key`. A `sandbox_paths` that is not an array of strings is `wrong_type`; an entry that is not absolute, holds a `.` or `..` component or a control character is `invalid_sandbox_path` (the new problem code) at parse time; `read_factory_config`, which knows the factory directory and the operator's home, then canonicalizes each existing entry (resolving links) and refuses with `invalid_sandbox_path` one that is, holds or lies in a refused path (decision 13): the factory directory; the operator's Manyhands data directory; the operator's home itself; and under the home, `.ssh`, `.gnupg`, `.config/gh`, `.git-credentials`, `.netrc`, `.aws`, `.config/gcloud`, `.kube`, `.docker`, `.password-store`, `.local/share/keyrings`, `.mozilla`, `.config/chromium`, `.config/google-chrome`, `.config/herdr` (the ticket-loop script's list, `scripts/ticket-loop:43-49`), and the harness logins `.claude`, `.claude.json`, `.codex`, `.local/share/opencode`, `.config/opencode`, `.cache/opencode` and `.local/state/opencode` (`:363-365`); and `/proc`, `/sys`, `/dev`, `/run` and `/tmp` themselves. An entry that does not exist is not a problem of the file: the start check refuses it (K-1, R-6).

**Expansion.** `HarnessSpec::expand(&self, prompt: &str, worktree: &Path, model: Option<&str>) -> Vec<String>`: the command with `{prompt}` and `{worktree}` replaced in every argument, and, when the agent names a model and the harness has `model_args`, those with `{model}` replaced put right after the first element (R-7). No shell is involved.

**The run request.** `RunRequest` gains `harness: String` and `model: Option<String>`, filled in `started` from the agent's definition and in `request_of` from the same definition when it is still defined (empty and `None` otherwise; `pack_out` reads neither).

**The pause** (decision 7, R-19). `PauseInput` gains `harnesses: &'a BTreeSet<String>`, the harnesses this machine can run: `factory.toml`'s harnesses whose program (the first argument of `command`) is found, as an absolute path or on the sandbox's `PATH`, in a folder the sandbox mounts (the system folders, `/nix/store`, `/run/current-system` and `sandbox_paths`). The dispatcher computes it once when it starts, from `factory.toml` and the process's `PATH`, so `--dry-run` and `factory status` show it. `serving` pauses an agent whose `harness` is not among them with `PauseReason::HarnessUnavailable` (`harness_unavailable`), after the agent's own definition reasons. The pause is ordinary: its events, its notice subject, `factory status`'s `paused`, and a run waiting at `returned` (C06b) are unchanged.

## Part G: `factory check` And The Probes (K-13)

`src/factory/check.rs`:

```rust
pub struct CheckInput<'a> { pub directory: &'a Path, pub home: &'a Path, pub data_directory: Option<&'a Path>, pub config: Option<&'a FactoryConfig>, pub tools: Result<Tools, MissingTool>, pub program: &'a WorkerProgram, pub nix: NixTrust, pub passed: &'a [(OsString, OsString)], pub host_variables: &'a [(OsString, OsString)], pub uid: u32, pub gid: u32 }
pub enum NixTrust { NoDaemon, Untrusted, Trusted, Unknown }
pub struct CheckReport { pub ready: bool, pub checks: Vec<Check> }
pub struct Check { pub name: &'static str, pub state: CheckState, pub reason: Option<String> }
pub enum CheckState { Ok, Failed, Missing, Skipped }
pub fn check(input: &CheckInput, sleep: &mut dyn FnMut(Duration), clock: &dyn Clock) -> CheckReport;
```

**The scratch worker.** The probes run in the real `Harness` shape around a scratch worker: a temporary folder in the system's temporary directory holding `work/{repo,data,home,build,cache}`, `in`, `out` and the resolv.conf, mounted at the paths a worker named `.check` would have under the factory directory (`<factory>/workers/.check/...`), which bwrap makes inside the sandbox; nothing is created under the factory directory, and the temporary folder is removed after. `.check` is not a valid worker name, so no worker's folders can collide with it.

**The checks, in order**, each `Skipped` when an earlier one it needs has not passed: `bwrap`, `pasta`, `ip` (`Missing` when not found); `nix_daemon` (`Ok` when there is no daemon socket or the daemon reports the operator untrusted, `Failed` when trusted or unknown; decision 10); `sandbox_paths` (each entry exists outside); `sandbox` (a `Prepare`-shaped scratch sandbox runs the `probe` stage with no targets); `network` (the `Harness`-shaped scratch sandbox does the same); then one `probe` in the `Harness` shape with these targets, each a check:

- `home`: inside, the operator's home path holds nothing but the folders that lead to the scratch worker's mounts, and `HOME` is an empty folder.
- `keys`: none of these exists inside: the operator's `~/.ssh`, the operator's Manyhands data directory, the refused paths of decision 13 that exist outside, and the factory directory's `store.sqlite3`, `data`, `clones`, `logins`, `logs` and `exchange`.
- `agent`: `SSH_AUTH_SOCK` is unset, and the host's agent socket path, when the dispatcher has one, does not exist inside.
- `variables`: none of Part B's absent names is set, and no variable inside has the value the dispatcher's own variable of that name has, for every variable the dispatcher has that K-3 does not pass.
- `sockets`: a connection to an abstract Unix socket the check listens on outside is refused; `/run/user/<uid>/bus`, `/tmp/.X11-unix` and the host's `XDG_RUNTIME_DIR` do not exist inside; the session keyring holds no key the dispatcher's has (the check adds a marker key to its own session keyring for the probe and removes it after).
- `loopback`: a TCP connection to a listener the check opens on the host's `0.0.0.0`, tried inside at `127.0.0.1`, at the namespace's default gateway and at every address of the host, fails within one second each.
- `inbound`: a listener the probe opens inside on `0.0.0.0` is not reachable from the host at `127.0.0.1` on that port.
- `link_local`: TCP connections to `169.254.169.254:80` and to a link-local IPv6 address of the host's fail at once with `EACCES` or another routing error, not a timeout.
- `nix_store`: `/nix/store` is readable when it exists outside, and the daemon socket is present inside exactly when `nix_daemon` passed with a daemon.

`ready` is true when every check is `Ok`. The probe's logic is library code (`stage::probe(targets) -> ProbeReport`), so a test runs it outside any sandbox, where every target must report the hazard present: the proof that each probe can fail (Testing). `factory run`'s start check (Part H) is this list, from `bwrap` through `link_local`.

**Nix trust.** When `/nix/var/nix/daemon-socket/socket` exists, the CLI runs `nix --extra-experimental-features nix-command store info --store daemon --json` (`nix` from `PATH`) with a 10-second limit and reads `trusted`; no `nix`, a failure or no answer is `Unknown` (U-5).

**The verb.** `factory check`: a read, `Availability::Available("C5")`, refusing `--repo`, no options. It answers `platform_unsupported` off Linux; `invalid_path` (with `factory_check`'s data empty) when no factory directory can be determined; `invalid_configuration` with `factory_run`'s data when `factory.toml` has a problem other than `missing_file` (a missing file is no problem here: the check needs no `factory setup`); and otherwise `ok` with data `factory_check`: `ready` and `checks` (`name`, `state`, `reason`). Human output prints one line per check. Cycle 07b adds its checks after these.

## Part H: `factory run` Given Its Host (K-14)

`RunEnvironment` (F-7) gains `sandbox: &mut dyn FnMut(&SandboxQuery) -> Result<SandboxSettings, SandboxRefusal>`, which production fills with `Tools::find`, the Nix trust, the start check and the settings' construction, and tests fill with a stand-in (R-20). In `answer_run`, when not `--dry-run`, after the checks of the directory and its folders and before the lock: a refusal answers the new code `sandbox_unavailable` with `factory_run`'s data (`code`, `path` null, `reason` naming the missing tool, a missing `sandbox_paths` entry, a trusted Nix user, or the failed check by name; `problems` empty). Then `Dispatcher::new(.., &mut Unused, ..).with_host(&mut host, &mut polls)`; `Unused` is a `Polls` in `dispatcher.rs` answering `internal_error` with a `debug_assert!` that it is not called (R-8). `--dry-run` keeps today's construction and needs no tool. The `harnesses` set of Part F is computed from the same settings.

`sandbox_unavailable` is a new `ResultCode` after the factory's others, blocked (exit 3), message "The sandbox's tools are missing or cannot start.", no recovery (an arm in `outcome.rs`'s `recovery`), with a `factory_run` golden from a CLI row (`tests/cli/factory.rs`, `PATH` holding no tool), so it needs no entry in `CODES_NO_FIXTURE_CAN_PRODUCE`.

**`--once` and `--until-idle`** (C06c obligation 2): if Cycle 06c has merged by Task 9, the flags are wired to its library loop, their messages and pinned tests rewritten; otherwise they stay as 06c leaves them, and whichever of 06c and 07 merges second does it. Either way they refuse with `sandbox_unavailable` like a plain run.

## Testing

Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows. Real-sandbox tests begin with `sandbox_or_skip`, use test settings with no Nix daemon and no `sandbox_paths`, and need no network beyond the host: pasta works on a host without a route, using its link-local fallback (U-6), and no committed row connects outside the host; DNS and outbound connections are recorded in the ledger by Task 6a's checkpoint, not as rows.

- **The worker program in tests** (R-11), as Part C says; the test binary is also mounted read-only at its own path through the settings' `read_only`, so a scripted harness can run it.
- **The scripted harness**: a `HarnessSpec` whose command is `/bin/sh -c <script>` (present on NixOS and Debian-like systems through `/bin`), or the test binary with `--exact factory::host_tests::harness_child --nocapture` for a script that needs the library (committing in the worktree). A harness that ignores SIGTERM is `sh -c 'trap "" TERM; echo ready > <marker>; while :; do sleep 1; done'`, and the test waits, through the injected sleeper, for the marker before it calls `end`.
- **Cycle 06b's `RunWorld`** (`end_to_end_tests.rs`) with a `drive` variant that takes the `SandboxHost`, for the end-to-end row.

The tables, each written first and red against a stub:

| Test | What | Tools |
| --- | --- | --- |
| `factory::sandbox_tests::the_arguments` | each shape's full argument list and environment from fixed specs (with and without the Nix daemon, a resolv.conf whose target is under `/run`, blocked addresses, `sandbox_paths`) | none |
| `factory::sandbox_tests::the_environment` | K-3: passed, set and absent names, `PATH`'s first entry, relative entries dropped, the test program's variable | none |
| `factory::sandbox_tests::tools_are_found_in_order` | `Tools::find` over a temporary `PATH`: order, non-executables, folders, relative entries, a link kept as found | none |
| `factory::config_tests::harnesses_and_sandbox_paths` | every problem of Part F at parse time, and `read_factory_config`'s canonical refusals (a link into a refused path, the home, the factory directory, a missing entry accepted) | none |
| `factory::config_tests::harness_commands_expand` | Part F's expansion, with and without a model and `model_args` | none |
| `factory::pack_tests::returned_objects` | a new file, a changed subtree skipped, a restored old blob, a second branch, a branch at a blob, a gitlink | none |
| `factory::pack_tests::the_scan` | `write_pack` passes and indexes; `REF_DELTA` (libgit2's builder) and `OFS_DELTA` (hand-built), an object over the bound, a total over the bound, a short or overlong zlib stream, an unknown type, a long size header, trailing bytes; and `write_pack`'s limit | none |
| `factory::stage_tests::the_cache_configuration_is_removed` | K-6: the five entries as a file, a link and a folder, a missing one; `cache/cargo` as a link; a read-only folder; the work root's mode | none |
| `factory::stage_tests::the_probe_sees_the_host` | each probe run outside any sandbox, against hazards the test sets up, reports each present | none |
| `factory::stage_tests::stages_and_their_statuses` | `run_stage`'s exits: unknown stage, malformed request, `NotThisRun`, a clone that cannot be read giving an empty pack | none |
| `factory::host_tests::a_run_and_its_stages` | prepare, harness and pack in real sandboxes: each end of Part D's table, the log's content with escapes removed and its 64 MiB cut, the harness unable to write `out/run` or to `chmod` the work root | real |
| `factory::host_tests::nothing_outlives_a_run` | `end` before and during the harness (SIGTERM caught and exiting; SIGTERM ignored, killed after the grace), a second `end`, `pack_out` ending a live harness, and a parent killed while its sandbox runs (a re-executed test child, as `lock_tests.rs:58-66` does, that starts a sandbox, writes its pasta's process ID and is SIGKILLed; the row waits, through the sleeper, for that process ID's `/proc` entry to go, up to 5 seconds) | real |
| `factory::check_tests::the_sandbox_hides_the_host` | every check `Ok` with the tools present and test settings | real |
| `factory::end_to_end_tests::a_sandboxed_run_publishes` | `RunWorld` with the sandbox host: `harness_child` commits a file; ticks until the run is published | real |
| `factory::pause_tests::skips_and_pauses` | a new row: an agent whose harness is unknown, and one whose program is missing (E-8) | none |
| `tests/cli/factory.rs` | `factory check` refuses `--repo` and answers its golden with `PATH` holding no tool; `factory run` answers `sandbox_unavailable` with its golden; `--factory-worker probe` with `{}` prints a report as its last line and `--factory-worker nonsense` exits 2; the off-Linux row includes `check` | none |
| `src/bin/manyhands-cli/dispatcher_tests.rs` | `factory check` with no factory directory answers `invalid_path`; `factory run` with a refusing stand-in answers `sandbox_unavailable` and with `--dry-run` never asks it | none |

## Named Edits To Pre-Existing Tests

Counts are as at the merge (Conventions).

- E-1. `tests/cli/inventory.rs`: the verb count grows by one (`:516`); `factory check` joins `NO_INPUT` and `DATA`.
- E-2. `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt` gain `factory check`.
- E-3. `src/bin/manyhands-cli/catalog_tests.rs`: `DESIGN` (`:132-137`) and the repo rule's `matches!` (`:182`) gain `check`.
- E-4. `tests/cli/factory.rs`: `factory_verbs_refuse_repo` (`:2261`) and the off-Linux test near `:2455` gain `check`.
- E-5. `src/results_tests.rs`: `DESIGN_CODES` gains `sandbox_unavailable`, and the ordered messages its message.
- E-6. `tests/mutation_contract.rs`: `CODES_NO_MUTATION_GOLDEN_HAS` gains `sandbox_unavailable` ("a refusal of `factory run`, not a mutation"); `DATA_ROOTS` gains `factory_check`; `tests/support/cli.rs`'s `CLI_CASES` gains the `factory check` and `factory run` (`sandbox_unavailable`) goldens' cases.
- E-7. `tests/read_contract.rs`: `contract_enumerations()` gains `factory_check`'s `state` enum.
- E-8. `src/factory/pause_tests.rs`: `skips_and_pauses` gains the rows of Testing; the `PauseInput` literal (`:156`) gains `harnesses`.
- E-9. `src/factory/config_tests.rs`: the `FactoryConfig` literals (`:70, 94`) gain `harnesses: vec![]` and `sandbox_paths: vec![]`.
- E-10. `src/factory/exchange_tests.rs`: `pack_of` (`:46`) and `run_tests.rs`'s `loses_the_tree` (`:3637`) write their packs with `pack::write_pack`, keeping the objects they hold; `BOUNDS` (`:177`) gains `object_bytes` and `inflated_bytes`; `refusal_rows` gains a row for each new code; and its rows "a corrupt body" and "a truncated pack" expect what the scan now answers first (`pack_delta` or `pack_malformed`, as Task 2 finds), not `pack_refused`, since the scan reads the body before the indexer does.
- E-11. Every `RunRequest` literal in tests (Task 0 lists them) gains `harness` and `model`.
- E-12. `src/bin/manyhands-cli/dispatcher_tests.rs`: `run_with`'s `RunEnvironment` gains the sandbox stand-in, answering a passing `SandboxSettings` over a `TestHost`-like stand-in host, so `run_answers_factory_running_for_a_held_lock_and_invalid_path_for_a_fifo` (`:1088`) and `an_interrupt_stops_a_run_after_its_first_tick` (`:1218`) keep their assertions.
- E-13. The tests' `World` (`dispatcher_tests.rs:433-449`) and every other test-written `factory.toml` whose agents run (Task 0 lists them) gain `[harness.claude]` with `command = ["/bin/sh", "-c", "true", "{prompt}"]` (`/bin/sh` exists on NixOS and Debian-like systems), so their agents stay unpaused; `pause_tests`' `harnesses` holds `claude`.

Each only adds this Cycle's names, fields, rows or configuration to what a test pins or builds, except E-10's changed expectations for two rows and E-12's stand-in, which keep every other assertion. Task 0 confirms them; any other pre-existing test that fails is logged as E-14 onward and waits for the owner.

## Document Amendments

- D-1. RFC "Workers": dated by this Cycle, saying what the code does: the three shapes, their mounts and variables, the Nix daemon only for an untrusted operator, pasta's options, the `net` stage's prohibit rules and `ip`, the resolv.conf, the identity, capabilities and keyring, nested user namespaces allowed, the internal stage, the host's stages and ends, ending a run, the parent-death signal, the caches and the removed files, the custom harness (`model_args`, the departure of decision 12) and `sandbox_paths`, the run's log; and no resource limits (decision 14).
- D-2. RFC "The factory directory": `factory.toml`'s `harness` tables, `sandbox_paths` and `invalid_sandbox_path`.
- D-3. RFC "The dispatcher" (Cycle 06b's amendment): the returned pack holds no deltas; the scan, its three codes and two bounds (eleven refusal codes); a worker's unreadable clone flagged, not waited on; obligation 9 met. The pause list gains `harness_unavailable`.
- D-4. RFC "Safety rails, notices and operating commands": `factory check`'s checks in this Cycle; logs cut at 64 MiB with escapes removed as written.
- D-5. CLI contract: `factory check` in the taxonomy and the counts; `factory run`'s refusal in its order, its start check and that it starts workers; `sandbox_unavailable` in the codes (`:1173`); `harness_unavailable` among `factory status`'s reasons; `factory run`'s events now printed (`:1106`); the internal `--factory-worker` entry described as internal, Linux only and outside the contract's stability. The taxonomy row and the counts are written in Task 7 with the verb, since `tests/cli/inventory.rs` reads them.
- D-6. PRD `MH-WORKER-001`: a dated note that the sandbox mounts no home at all, rather than a read-only one with hidden paths.
- D-7. The overview skill's `errors-and-exit-codes.md` (both copies: `sandbox_unavailable`, and `platform_unsupported`'s row gaining `factory check`) and `docs/research/wave-03-api-audit.md`; AGENTS.md's sentence (decision 15).

## Rulings

Each with what it costs if wrong.

- R-1. **The worker's side is an internal entry of `manyhands-cli`**, checked before clap. Cost: a person can type it; it does only what the library does.
- R-2. **The new `unsafe` lives only in `process.rs`**: the `pre_exec` closure (`prctl`, `getppid`, `keyctl` via `libc::syscall`, `_exit`, all async-signal-safe) and the `kill` wrappers. uid and gid come from `/proc/self`'s metadata, safely. Cost: a mistake in a dozen lines that run between `fork` and `exec`; the final review reads them.
- R-3. **`end` is an inherent method of `SandboxRun`** with Cycle 06c's signature and behavior, used by `pack_out`; whichever of 06c and 07 merges second adds the trait's one-line implementation (C06c obligation 1). Cost: a merge of one signature.
- R-4. **No fd-relative traversal of the exchange** (Part D, "What outlives a run"). Cost: a flaw leaves Cycle 06b's Known Limit as it is.
- R-5. **The bounds**: 512 MiB for one object and 4 GiB in all, inflated; with no deltas every version counts. Cost: a run that commits large generated files is flagged; the operator clears it.
- R-6. **A missing `sandbox_paths` entry refuses `factory run`** (`sandbox_unavailable`) and fails `factory check`; it is not a problem of the file. Cost: a path that appears later needs a restart.
- R-7. **A model with no `model_args` is not passed** (decision 12). Cost: an agent runs a custom harness on its default model.
- R-8. **`Unused` polls** answer `internal_error`. Cost: none unless the dispatcher's polling changes.
- R-9. **The pack's objects are read from the given commits' trees, not their history.** Cost: a restored old blob is sent again.
- R-10. **The DNS forwarding address is `198.18.0.53`** (RFC 2544's benchmarking range). Cost: a network that routes 198.18.0.0/15 loses that one address in a sandbox.
- R-11. **Tests run the worker program as the test binary** with a variable; the production entry has its own CLI rows. Cost: none beyond the variable.
- R-12. **`factory run` checks the sandbox before the lock.** Cost: none.
- R-13. **`factory check` answers `ok` with its findings as data.** Cost: a script reads `ready`.
- R-14. **The harness gets the work folder's subfolders, not the folder**, so it cannot change the mode the dispatcher checks. Cost: none.
- R-15. **Logs are pumped**: escapes removed, 64 MiB per run. Cost: a thread per stage; a long run's log ends early.
- R-16. **The host's own addresses are prohibited in the harness's network**, with the link-local ranges and AWS's IPv6 metadata address, read when each run starts. This applies RFC decision 19 ("none of the host's loopback services") to services bound to every address, and decision 8 to rules a route cannot bypass. Cost: an address the host gains during a run is reachable until the next run; a harness cannot reach a service on the host by any address.
- R-17. **A harness that fails in the sandbox ends `exited`** with pasta's status; only a sandbox that could not be started, or whose rules failed, is `harness_failed`. Cost: a missing program or a bwrap error looks like a harness that exited non-zero, as the log shows; the pause of R-19 catches the common case before a run.
- R-18. **A worker's unreadable clone is flagged, not waited on.** Cost: a disk error inside the worker's clone is flagged as the worker's fault.
- R-19. **Decision 7 covers a harness whose program cannot be found** in the sandbox's folders, as well as an unknown name. Cost: a program that appears later needs a restart.
- R-20. **`factory run`'s sandbox check is injected through `RunEnvironment`**, so the CLI's unit tests run without tools. Cost: none.
- R-21. **Network-dependent behavior is recorded, not committed as rows.** Cost: DNS and outbound regressions show only at the next manual check or in Cycle 07b's real run.

## Unverified

- U-1. Settled by the review (F-15 3): bind at the link's target.
- U-2. Settled by the review (F-15 2): IPv6 link-local addresses go out; prohibited.
- U-3. **Ubuntu 24.04's runners** may need more than the sysctl (an AppArmor profile for bwrap and pasta). Native CI runs after merge; CI skips rather than fails, as decision 4 has it.
- U-4. **The parent-death signal follows the thread that spawned the child.** Task 6b checks that no child is spawned off the dispatcher's thread.
- U-5. **`nix store info --json`'s `trusted` field** on Nix 2.34: read in Task 7, with a fallback of `Unknown`.
- U-6. **pasta on a host with no route** uses its link-local fallback: Task 6a tries it with a namespace that has no route, or records that it could not.

## Design Checkpoint Obligations

Task 6a and Task 6b each start with their table red against a stub, then repeat F-15's experiments as rows or, for those that need the internet (DNS, outbound), as ledger records, and settle U-4 and U-6. A finding that changes K-2 to K-8 stops for the owner.

## Alternatives Rejected

- **The `net` stage as bwrap's parent with `--json-status-fd`**, to tell a bwrap failure from a harness's exit: more process handling for a distinction the log already makes (R-17).
- **pasta attached to bwrap's namespace** (`--block-fd`, `pasta <pid>`): more moving parts.
- **`--as-pid-1`**: the harness would ignore SIGTERM it does not catch.
- **A scanner that allows deltas** (decision 2), **netlink code for the rules** (decision 8), **`--disable-userns`** (decision 11), **resource limits now** (decision 14), **`{model}` in `command`** (decision 12).

## Risks

- **The harness reaches the internet and its worker's folders**, as the RFC accepts; the guard is the boundary.
- **Tools differ across distributions**; `factory check` says what is missing.
- **A memory-hungry harness shares the dispatcher's cgroup** (decision 14, Known Limit).

## Amendments In Execution

None yet.
