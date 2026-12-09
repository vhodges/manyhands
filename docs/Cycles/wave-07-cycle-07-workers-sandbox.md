---
id: 01M9EHCY4KG9R1P69EP608BCEQ
title: 'Wave 07 Cycle 07: Workers In A Sandbox: The Sandbox, The Network And The Host'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07: Workers In A Sandbox: The Sandbox, The Network And The Host

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`), branch `manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 07 design](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-design.md). Plan: [Cycle 07 implementation plan](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

Status: **draft**, revision 1, 2026-12-09. Not yet independently reviewed or approved. Nothing has been run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 9.

## Purpose And Authority

This is the ninth Cycle of Wave 07 and the first of two that put workers to work (decision 1). Cycle 06 (vh-eqzn3) built the factory directory, the store, `factory setup` and a resident `factory run` that starts no worker; Cycle 06b (vh-ydygm, merged at `889cc515`) gave the dispatcher runs behind a `WorkerHost` interface that only tests implemented, with the exchange, the guard, publishing and restart. This Cycle supplies the real host: the bubblewrap sandbox, the pasta network, the worker's side run inside it, a custom harness from `factory.toml`, the run's log, the bounds on what a worker returns, `factory check`'s sandbox probes, and `factory run` given its host, so that the factory runs workers for the first time. Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`) then adds the built-in harnesses, the harness home and its credential file, `factory login`, `factory follow` and the first real harness run. Cycle 06c (vh-0z35y), planned alongside, adds the rails, the actions and the operating commands.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 06b amend it: decisions 4, 6, 11, 15, 19 and 20; sections "The factory directory", "The dispatcher" (Before a run steps 3 and 4, After a run steps 1 and 2, and Cycle 06b's amendment), "Workers", "Safety rails, notices and operating commands" (`factory check`, logs, the command table), "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-WORKER-001` (the sandbox, the hidden credentials, each worker's own caches), `MH-TRUST-001` (no key or credential reachable in a sandbox), `MH-TRUST-003` (Linux only) and `MH-OPS-003` (a run's log, the self-check).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and the obligations they leave it: Cycle 06b (document `01M9BVVSK8RQ1N5RHNAC4R2MWA`: its obligations on Cycle 07, its decision 3, and its Known Limits on the exchange); Cycle 06 (document `01M999J779MM7KKNHYNEGR7VHZ`: the obligation that the sandbox mounts no factory directory and sets no `MANYHANDS_FACTORY_DIR`, and K-2's rule that new `factory.toml` keys arrive with the code that reads them); Cycle 05 (document `01M967SK60272SECG4R0XMZ0Y1`: obligation 9 and its decision 19); Cycle 03 (local-only registrations, which the worker's clone uses).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-4), and the agreement with Cycle 06c's planning recorded in this ticket's comment of 2026-12-09.

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 06b |
| Ticket branch holds current main | Yes: `origin/main` `c21a5394` merged into the branch as `db157c91` on 2026-12-09 (merged, not rebased; published). Task 0 merges main again |
| Dependencies | vh-eqzn3 (Cycle 06) and vh-ydygm (Cycle 06b), closed and merged (`a0905bbb`, `889cc515`). vh-pwd36 is ready |
| Shared files | Cycle 06b's `src/factory/{worker,exchange,run}.rs` and `run/after.rs`; Cycle 06's `src/factory/{config,pause,dispatcher}.rs` and `src/bin/manyhands-cli/dispatcher.rs`; `src/results.rs` and `src/repository/mutation/outcome.rs` (one code) |
| Parallel Cycle | Cycle 06c (vh-0z35y), planned alongside, edits `config.rs`, `worker.rs`'s `WorkerRun` and `RunEnd`, the store and the CLI's `factory` verbs. Agreed on 2026-12-09: 06c defines `WorkerRun::end(grace)` and `RunEnd::RateLimited`, owns `run_timeout_minutes`, `max_runs` and `rate_limit_backoff_minutes`, and builds `--once` and `--until-idle` in the library; this Cycle changes `RunRequest`, `pack_worker` and the exchange's reading and no store table, implements `end` on its host, wires `Dispatcher::with_host` and makes `--once` and `--until-idle` available once 06c has built them. Whichever merges second merges `config.rs` and `worker.rs` |
| Dependents | Cycle 07b (vh-d0s9y) puts the built-in harnesses, the harness home and logins behind this Cycle's host; Cycle 08 (vh-pv168) depends on Cycles 06c, 07 and 07b |
| Deployments | none: no factory directory on any machine has run a worker, since `factory run` started none before this Cycle |
| Tools on the planning machine | bubblewrap 0.12.0 on `PATH` only through the Claude Code and Codex wrappers; pasta absent (fetched from nixpkgs for the planning experiments); `ip` present |

## Scope

1. **The tools and the start check** (K-1): bwrap, pasta and `ip` found on `PATH`; a sandbox started once to prove they work.
2. **The sandbox** (K-2, K-3): three shapes from one builder, mounting by allow-list, with the environment cleared to an allow-list, running as the operator's uid with no capabilities.
3. **The network** (K-4; RFC decision 19, decision 8): the harness's sandbox in pasta's namespace with no way to the host's loopback, a blackhole for link-local addresses, and DNS through pasta; preparing and packing with no network.
4. **The worker's side in the sandbox** (K-5): an internal stage of `manyhands-cli` that runs Cycle 06b's `prepare_worker` and `pack_worker`, and the probe.
5. **Caches and build output** (K-6; RFC decision 20, decision 5).
6. **The sandbox host** (K-7): Cycle 06b's `WorkerHost` and `WorkerRun`, ending a run, nothing outliving a run.
7. **The returned pack** (K-8; Cycle 05's obligation 9, Cycle 06b's decision 3, decision 2): no deltas, and its inflated size bounded before it is indexed.
8. **A custom harness and the sandbox's paths** (K-9): `factory.toml`'s new keys, the run request's harness and model, and the `harness_unavailable` pause (decision 7).
9. **The run's log** (K-10).
10. **`factory check`** (K-11): the sandbox probes.
11. **`factory run` given its host** (K-12): the `sandbox_unavailable` refusal (decision 6), and `--once` and `--until-idle` once Cycle 06c has built them.
12. **Devenv and CI** (K-13; decision 4).
13. **Amendments** to the RFC, the CLI contract and the skills' code list (design D-1 to D-5).
14. **Tests**: library unit tests, real-sandbox tests where the tools exist (required under Devenv), CLI rows for `factory check` and the new refusal; no new integration target and no SSH case (the ticket).

## Explicit Exclusions And Downstream Obligations

**Cycle 07b's** (vh-d0s9y): the built-in harnesses for Claude Code, Codex and OpenCode; the rate-limit patterns, of the built-in harnesses and of a custom one, and reporting `RunEnd::RateLimited`; the harness home rebuilt from the skill, plugin and settings sources and the credential file from `logins/<harness>/`; `factory login` (by sign-in flows that need no browser on the machine, decision 3); `factory check`'s harness, login, definition and key checks; `factory follow`; and one real harness run on a test ticket.

**Cycle 06c's** (vh-0z35y): the rails (the timeout that calls `end`, the maximum runs, stuck tickets, the backoff), `factory stop --now` (which calls `end`), the actions and notices, `factory clear`, `factory status --watch` and `--id`, and `--once` and `--until-idle` in the library.

**Cycle 08's** (vh-pv168): this project's definitions and skills, and the PRD's journeys.

**This Cycle's obligations on Cycle 07b**, carried to its planning:

1. **The harness home** lives at `workers/<worker>/home`, which `prepare_worker` empties at every run (K-6), and `HOME` points at it (K-3). The credential file is mounted into the `Harness` shape only; the builder's mount list (design Part B) is where it goes.
2. **Built-in harnesses** are `HarnessSpec`s the host knows beside `factory.toml`'s; whether a custom harness may take a built-in's name is 07b's to decide. The pause `harness_unavailable` reads the host's names (K-9).
3. **`factory check`** gains its checks after this Cycle's, in the same `factory_check` data.
4. **`factory follow`** reads `logs/run-<run>.log` (K-10), which holds the harness's output as it wrote it.

**This Cycle's obligations on Cycle 06c**, carried to its planning (agreed 2026-12-09):

1. **`end`**: this Cycle's `SandboxRun` has `fn end(&mut self, grace: Duration)` as an inherent method (design R-3); whichever Cycle merges second makes it `WorkerRun`'s.
2. **The host's failures** keep their four codes; `start` answers `harness_failed` only for a harness the machine lacks, which the `harness_unavailable` pause keeps from happening.
3. **`--once` and `--until-idle`**: if Cycle 06c merges second, it makes them available, since this Cycle gives `factory run` its host.

**Cycle 06b's obligations on this Cycle** are met as follows: `prepare_worker` and `pack_worker` in a fresh sandbox with no network, before the harness and after it, with the run's end reported (K-5, K-7); the harness cannot write `exchange/<worker>/out/run` (K-2); a `pack_out` after the dispatcher stopped first ends any harness still running for that worker (K-7); K-7 of Cycle 06b's reading stays the dispatcher's, outside any sandbox (K-8 reads it there); obligation 9's bounds (K-8); and no process on the worker's side writes `exchange/<worker>/` itself or outlives its run (K-2, K-7), so the exchange's traversal stays as it is (design R-4).

**Cycle 06's obligation** (no factory directory mounted, no `MANYHANDS_FACTORY_DIR` set) is met by K-2 and K-3; its K-2 rule by K-9's keys, which arrive with the code that reads them. **Cycle 05's obligation 9** is met by K-8.

## Departures From The RFC And The Ticket

- **The sandbox's flags.** The RFC lists `--die-with-parent --unshare-pid --unshare-ipc --new-session`; this Cycle adds a user namespace with the operator's uid and gid, every capability dropped, and the UTS and cgroup namespaces (K-2), because a bwrap started by pasta's root would otherwise keep capabilities over the network namespace (design F-15 2).
- **The network needs a third tool.** pasta cannot refuse a destination, so decision 19's "no link-local addresses" is a blackhole route that `ip` adds inside pasta's namespace before the sandbox starts (decision 8). A worker does not start without bwrap, pasta or `ip`.
- **The worker's side is an internal entry of `manyhands-cli`** (`--factory-worker <stage>`), not a catalog verb (design R-1).
- **The home is empty and the worker's own.** The PRD's "read-only home" with hidden paths becomes no home at all: `HOME` is `workers/<worker>/home`, emptied at every run, and nothing of the operator's home is mounted (the RFC's "empty home").
- **The returned pack holds no deltas** (decision 2), so obligation 9's delta depth is bounded at zero rather than measured.
- **`factory check` in this Cycle checks the sandbox only**; its harness, login, definition and key checks are Cycle 07b's.
- **The real harness run** in the ticket's acceptance moves to Cycle 07b (decision 1); this Cycle's run is through a scripted harness in real sandboxes.

## Required Contract

K-1. **The tools and the start check.** bwrap, pasta and `ip` are each the first executable regular file of that name in the dispatcher's `PATH`, found once when `factory run` (not `--dry-run`) or `factory check` starts. The start check runs the harness's sandbox shape, with the route and pasta, around the internal `probe` stage with nothing to probe, with a limit of 30 seconds, and passes when it exits 0.

K-2. **The sandbox.** Every sandbox is bubblewrap with `--die-with-parent --new-session`, a new user namespace with the operator's uid and gid and every capability dropped, and new PID, IPC, UTS and (when the kernel allows) cgroup namespaces; the `prepare` and `pack` sandboxes also have a new network namespace with only loopback. Its root holds only: the system folders `/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64`, `/etc` and `/nix` (the Nix store and its daemon's socket) read-only, each when it exists, and NixOS's `/run/current-system`; a private `/proc`, `/dev`, `/tmp`, `/run` and runtime folder; the dispatcher's own program read-only at `/run/manyhands/bin/manyhands-cli`; `factory.toml`'s `sandbox_paths` read-only, each at its own path; and, at the paths they have outside, the worker's folders by shape: for `prepare`, `workers/<worker>` (writable), `exchange/<worker>/in` (read-only) and `exchange/<worker>/out` (writable); for the harness, `workers/<worker>` (writable) only, and a resolv.conf the host writes at `/etc/resolv.conf`; for `pack`, `workers/<worker>` and `exchange/<worker>/in` read-only and `exchange/<worker>/out` writable. Nothing else of the operator's home or the factory directory is mounted: not `store.sqlite3`, `data/`, `clones/`, `logins/`, `logs/`, another worker's folders, nor, in the harness's sandbox, any exchange folder. The harness's working directory is the ticket's worktree.

K-3. **The environment** is cleared. From the dispatcher's environment, when set, only `PATH` (with `/run/manyhands/bin` first), `LANG`, `LANGUAGE`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES`, `TZ`, `TZDIR`, `LOCALE_ARCHIVE`, `SSL_CERT_FILE`, `NIX_SSL_CERT_FILE`, `NIX_REMOTE`, `NIX_PATH`, `USER` and `LOGNAME` pass. The host sets `HOME` (`workers/<worker>/home`), `TMPDIR`, `XDG_RUNTIME_DIR`, `MANYHANDS_DATA_DIR` (`workers/<worker>/data`), `CARGO_HOME`, `CARGO_TARGET_DIR`, `XDG_CACHE_HOME`, `npm_config_cache` (K-6) and `NO_COLOR=1`. Every other variable is absent, `SSH_AUTH_SOCK` and `MANYHANDS_FACTORY_DIR` among them.

K-4. **The network** (RFC decision 19, decision 8). The harness's sandbox runs inside pasta, started with `--config-net -T none -U none --no-map-gw --dns-forward 198.18.0.53`, so that no port bound on the host's loopback is forwarded in and the gateway address is not mapped to the host. Before bubblewrap starts, the internal `net` stage, as root in pasta's namespace, adds a blackhole route for `169.254.0.0/16` with `ip`, and the sandbox is not started when that fails. The sandbox's `/etc/resolv.conf` names `198.18.0.53`, which pasta forwards to the host's first nameserver. Outbound connections, DNS included, work; the host's loopback services, abstract Unix sockets (a new network namespace has its own), the gateway-as-host and the IPv4 link-local addresses are unreachable, and the harness, with no capabilities, cannot remove the route.

K-5. **The worker's side in the sandbox.** `manyhands-cli --factory-worker <stage>`, checked before any other parsing and in no help, catalog or inventory, runs one internal stage: `prepare` (K-6, then Cycle 06b's `prepare_worker`), `pack` (Cycle 06b's `pack_worker`, with K-8's writer), `probe` (K-11's probes) or `net` (K-4's route, then bubblewrap). `prepare` and `pack` read the run's request as one JSON object on stdin and exit 0 on success, 3 for `not_this_run` and 1 otherwise; `probe` writes its report as one JSON object on stdout. Every stage exits 2 off Linux. `prepare` runs in the `prepare` sandbox before the harness and `pack` in a fresh `pack` sandbox after it, both with no network.

K-6. **Caches and build output** (RFC decision 20, decision 5). `workers/<worker>/build/cargo` is `CARGO_TARGET_DIR`; `workers/<worker>/cache/cargo`, `cache/xdg` and `cache/npm` are `CARGO_HOME`, `XDG_CACHE_HOME` and `npm_config_cache`. Both folders survive between a worker's runs, and no other worker mounts them; the Nix store is the only store workers share. Before each run, inside the `prepare` sandbox, `config`, `config.toml`, `credentials` and `credentials.toml` are removed from `cache/cargo`, and `.npmrc` from `cache/npm`, whatever each is; then the rest of `workers/<worker>` except `build` and `cache` is emptied as Cycle 06b does, and `home` is made empty.

K-7. **The sandbox host.** `start` returns at once, having started the `prepare` sandbox. The run then goes on as the dispatcher asks `finished`: when `prepare` exits 0 the harness starts; when the harness exits, `pack` starts; when `pack` exits 0 the run ends `exited` with the harness's status. A `prepare` that fails ends the run `failed:prepare_failed`; a harness that a signal ended, or that could not start, `failed:harness_failed`; a `pack` that exits 3, `failed:not_this_run`; any other `pack` failure, `failed:pack_failed`. Once ended, every asking answers the same end. `end(grace)` ends `prepare` or `pack` at once, and sends the harness's process group SIGTERM and, at the first asking after `grace` on the injected clock with the harness still there, SIGKILLs the whole sandbox; the run then ends as above. `pack_out` first ends a live sandbox of that worker and waits for it, then runs `pack` and waits: 0 is success, 3 `not_this_run`, otherwise `pack_failed`. Every sandbox is in a process group of its own, so the terminal's Ctrl-C never reaches it, and has a parent-death signal of SIGKILL, so a dispatcher that ends, however it ends, leaves no process of a worker running; a run reports its end only after its `pack` has exited. A harness the host does not know answers `start` with `harness_failed`.

K-8. **The returned pack** (Cycle 05's obligation 9, decision 2). `pack_worker` writes a version 2 pack of whole objects only: every commit the worker's branches reach that the given refs do not, and every tree and blob of those commits that is not in the given commits' trees, each deflated, with a SHA-1 trailer. Before indexing, the dispatcher's reading of `out/pack` checks every entry: a delta (`OFS_DELTA` or `REF_DELTA`) is refused with `pack_delta`, an object larger than 512 MiB inflated with `object_too_large`, more than 4 GiB inflated in all with `inflated_too_large`, and any malformed entry, zlib stream or trailer length with `pack_malformed`. Each refusal flags the ticket with rule `exchange`, as Cycle 06b's are. The check reads each byte once, inflating as it goes, and keeps no object in memory. The pack's delta depth is therefore zero.

K-9. **A custom harness, the sandbox's paths and the pause.** `factory.toml` takes `sandbox_paths`, a list of absolute paths, and `[harness.<name>]` tables with `command` (a list of arguments, one holding `{prompt}`, any holding `{worktree}`) and an optional `model_args` (holding `{model}`). Each is checked as the design's Part F lists, with the problems `invalid_name`, `wrong_type`, `missing_key`, `empty_list`, `invalid_command`, `unknown_key` and the new `invalid_sandbox_path` (a path not absolute, with a `.` or `..` component or a control character, or that is, holds or lies in the factory directory). A harness runs as its command with `{prompt}` and `{worktree}` replaced, and, when the agent names a model and the harness has `model_args`, those with `{model}` replaced right after the program, with no shell. The run's request carries the agent's harness and model. An agent whose harness the host cannot run is paused with the reason `harness_unavailable` (decision 7), reported as every other pause.

K-10. **The run's log.** `logs/run-<run>.log`, mode 0600, opened without following links: any failure line of `prepare`, the harness's standard output and error as it wrote them, and any failure line of `pack`, in that order. Nothing else of the run is logged there, and the dispatcher writes no key material, passphrase or credential to it.

K-11. **`factory check`.** A read, Linux only, refusing `--repo`, with no options, that creates nothing and needs no `factory setup`. It answers `platform_unsupported` off Linux, `invalid_path` when no factory directory can be determined, `invalid_configuration` for a `factory.toml` with problems, and otherwise `ok` with data `factory_check`: `ready`, and `checks`, each with a `name`, a `state` (`ok`, `failed`, `missing` or `skipped`) and a `reason`. The checks, in order: `bwrap`, `pasta`, `ip`, `sandbox`, `network`, and from inside the harness's sandbox shape, `home`, `keys`, `agent`, `variables`, `sockets`, `loopback`, `link_local` and `sandbox_paths`, as the design's Part G defines them. `ready` is true when every check is `ok`.

K-12. **`factory run` given its host.** Unless `--dry-run`, `factory run` refuses, after its checks of the directory and its folders and before the lock, with the new code `sandbox_unavailable` (blocked, exit 3; data `factory_run` with the reason naming the missing tool or the failed start) when K-1's tools are missing or its start check fails (decision 6), and otherwise runs the dispatcher with the sandbox host, so that workers run. `--dry-run` is unchanged and needs no tool. `--once` and `--until-idle` become available when Cycle 06c has built them in the library.

K-13. **Devenv and CI** (decision 4). Devenv provides bubblewrap, passt and iproute2 and sets `MANYHANDS_REQUIRE_SANDBOX=1`. The Build workflow's Linux jobs install the three, allow unprivileged user namespaces where AppArmor restricts them, and set the same variable. A test that starts a real sandbox fails when the variable is `1` and the tools are missing or cannot start, and is otherwise skipped with a line naming why.

## Acceptance And Exit Evidence

Planned; nothing has been run.

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1, K-13 | `factory::sandbox_tests::tools_are_found_in_order`; the Devenv shell and the workflow's diff; the real-sandbox tests running, not skipped, in the local gate | |
| A2 | K-2, K-3 | `factory::sandbox_tests::{the_arguments, the_environment}` | |
| A3 | K-2 to K-4 | `factory::check_tests::the_sandbox_hides_the_host` (real), and `factory::stage_tests::the_probe_sees_the_host`, which shows each probe can fail | |
| A4 | K-5, K-7, K-10 | `factory::host_tests::a_run_and_its_stages` (real), test first, with a design checkpoint | |
| A5 | K-7 | `factory::host_tests::nothing_outlives_a_run` (real), test first, with a design checkpoint | |
| A6 | K-6 | `factory::stage_tests::the_cache_configuration_is_removed` | |
| A7 | K-8 | `factory::pack_tests::{returned_objects, the_scan}`, and the named edit E-10 | |
| A8 | K-9 | `factory::config_tests::{harnesses_and_sandbox_paths, harness_commands_expand}`, `factory::pause_tests::skips_and_pauses` (E-8) | |
| A9 | K-11 | A3, and the `factory check` rows in `tests/cli/factory.rs` with its golden | |
| A10 | K-12 | the `factory run` row in `tests/cli/factory.rs` (`sandbox_unavailable`); `factory::end_to_end_tests::a_sandboxed_run_publishes` (real): a scripted harness's commit, through the sandbox host, checked and published | |
| A11 | Scope 13 | The amendments D-1 to D-5 | |
| A12 | AGENTS.md gates | Static gates; the fast tier; `mutation_remote` (an arm in `src/repository/mutation/outcome.rs`) and `cli_remote` (the CLI's `factory` verbs) once each | |

## Product-Owner Decisions

Decisions 1 to 9 of 2026-12-09, answering the planning questions:

1. **Two Cycles** (2026-12-09). This ticket keeps the sandbox, the pasta network, the host, the pack bounds, a custom harness from `factory.toml`, the run's log, `factory run`'s host and `factory check`'s sandbox probes; Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`), filed the same day, takes the built-in harnesses, the rate-limit patterns, the harness home and its credential file, `factory login`, `factory follow` and the real harness run. Chosen over one Cycle of fifteen tasks or more.
2. **The returned pack holds no deltas** (2026-12-09). The worker's side writes a pack of whole objects; the dispatcher refuses any delta and bounds the inflated size as it reads, before indexing. `flate2`, already in `Cargo.lock`, becomes a direct dependency. Chosen over a scanner that allows deltas and measures their depth, and over indexing in a child process with limits.
3. **`factory login` uses sign-in flows that need no browser on the factory's machine** (2026-12-09), since the factory runs mostly on a headless server; the host's network for login was also acceptable to the owner. Carried to Cycle 07b.
4. **Devenv and CI provide the tools, and the sandbox tests are required locally** (2026-12-09). Devenv adds bubblewrap and passt and sets the variable that makes a missing tool a failure; CI's Linux jobs install both and lift Ubuntu's restriction on user namespaces. Chosen over leaving CI to skip and over host-installed tools.
5. **Configuration files are removed from a worker's kept caches before each run** (2026-12-09): Cargo's `config`, `config.toml` and credentials files, and npm's `.npmrc`. Chosen over removing nothing.
6. **`factory run` refuses to start without its tools** (2026-12-09), with a new code, before any poll; `--dry-run` still works and `factory check` reports the same. Chosen over a dispatcher that runs and starts no worker.
7. **An agent whose harness this machine lacks is paused** (2026-12-09) with a new reason, rather than its runs failing and its tickets becoming stuck.
8. **Link-local addresses are blocked with `ip`** (2026-12-09): pasta cannot refuse a destination, so the step before the sandbox adds a blackhole route for `169.254.0.0/16` with iproute2's `ip`, which becomes a required tool beside bwrap and pasta. Chosen over netlink code in Rust and over a Known Limit that would let a harness on a cloud machine read its metadata service.
9. **`sha1` becomes a direct dependency** (2026-12-09), for the pack's trailer, beside `flate2`. Chosen over a hand-written SHA-1.

## Known Limits

- **No built-in harness yet.** Until Cycle 07b, an agent runs only on a custom harness of `factory.toml`; every other agent is paused `harness_unavailable`.
- **No timeout yet.** Until Cycle 06c's rails, a harness that never exits holds its worker until the operator stops the dispatcher a second time; `end` exists, but nothing calls it before 06c.
- **Logs are not bounded or removed.** Each run's log grows as its harness writes, in the 0700 factory directory; a harness's own output is logged as it is, as the RFC has it.
- **A tool installed only under the operator's home** (`~/.nix-profile`, `~/.local/bin`) is absent in the sandbox unless `sandbox_paths` names it.
- **IPv6 link-local addresses** are blocked only if Task 6 finds pasta carries them (design U-2); a metadata service at a unique-local IPv6 address is out of decision 19's scope.
- **A host whose `/etc/resolv.conf` is a link** may need the mount Task 6 settles (design U-1).
- **A worker's caches and build output** can carry what one of its runs planted into its later runs, on any repository it serves, never another worker's (RFC Risks); the configuration files of K-6 are removed, compiled build output is not.
- **A run that commits a generated file over 512 MiB, or 4 GiB in all,** is flagged (design R-5).
- **The internal `--factory-worker` entry** can be typed by a person; it does nothing the library does not.
- **The native CI runners** may need more than the sysctl to start bwrap (design U-3); native CI runs after merge.

## Open Questions

None open. The owner answered nine on 2026-12-09 (decisions 1 to 9).

**Notes for other records at approval** (the planning skill's step 9): Cycle 07b's ticket (vh-d0s9y) gets a note with the obligations above; Cycle 06c's ticket (vh-0z35y) a note with its three; the Wave 07 document's Cycle 07 section is already split (2026-12-09).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The ticket's scope is about fifteen tasks with several new mechanisms | decision | Decision 1 | The ticket |
| Planning research | libgit2 writes every delta by object ID and has no setting to stop it, so a depth bound needs a scanner that hashes objects | decision | Decisions 2 and 9 | design F-3 |
| Planning research | Sign-in flows call back to a localhost port a namespace cannot receive | decision | Decision 3 (Cycle 07b's) | The ticket-loop script's login, run outside its sandbox |
| Planning research | No tool is in Devenv or CI; bwrap is on `PATH` only through the harness wrappers | decision | Decision 4 | design F-14 |
| Planning research | The RFC leaves removing configuration files from the caches to planning | decision | Decision 5 | RFC Risks |
| Planning research | What `factory run` does without the tools, and with an agent whose harness is missing | decision | Decisions 6 and 7 | RFC "Workers" |
| Planning experiments | pasta forwards bound host ports and maps the gateway to the host by default | ruling | K-4's options | design F-15 1 |
| Planning experiments | pasta cannot refuse link-local destinations | decision | Decision 8 | design F-15 2 |
| Planning experiments | bwrap run as pasta's root keeps its capabilities; SIGTERM to pasta or bwrap does not reach the harness; a killed parent leaves the sandbox running | ruling | K-2's user namespace and dropped capabilities; K-7's process group, SIGTERM to the session and parent-death signal | design F-15 2, 4, 5 |
| Planning research | `prepare_worker` and `pack_worker` are library-only; nothing can run them in a child | ruling | K-5's internal entry (design R-1) | design F-2, F-11 |
| Planning research | The run's request names no harness or model | ruling | K-9 | design F-5 |
| Planning research | `Dispatcher::new` and `with_host` cannot share one `ServicePolls` | ruling | design R-8 | design F-6 |
| Planning research | Cycle 06c and this Cycle both edit `WorkerRun`, `RunEnd`, `config.rs` and the `factory` verbs | ruling | Agreed with Cycle 06c's planning; Entry Evidence | This ticket's comment of 2026-12-09 |
