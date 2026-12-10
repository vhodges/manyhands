---
id: 01M9EHCY4KG9R1P69EP608BCEQ
title: 'Wave 07 Cycle 07: Workers In A Sandbox: The Sandbox, The Network And The Host'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07: Workers In A Sandbox: The Sandbox, The Network And The Host

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`), branch `manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 07 design](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-design.md). Plan: [Cycle 07 implementation plan](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

Status: **draft**, revision 2, 2026-12-10. Revision 1 had three independent reviews; revision 2 has not been independently reviewed. Not approved. Nothing has been run.

Revision history:

- Revision 1 (Cycle document `b958a06b`, design `3b671a15`, plan `cc1b9398`): first draft, after the owner's decisions 1 to 9.
- Revision 2: three independent reviews of revision 1 (source and feasibility: 3 Blocking, 11 Important, 12 Minor; contract, consistency and completeness: 1 Blocking, 27 Important, 21 Minor, 11 owner questions; adversarial: 2 Blocking, 12 Important, 7 Minor), each finding checked against the source, an authority or the reviewers' experiments before it was applied, and the owner's decisions 10 to 15. The Nix daemon is mounted only for an untrusted operator (K-2); pasta forwards nothing inward and the harness's network prohibits the host's own addresses and the link-local ranges by rules a route cannot bypass (K-4); the run's end is what pasta reports (K-7); ending a run waits until its processes are gone (K-8); a worker's own faults in the pack are flagged, not waited on (K-9); the log is pumped and cut (K-10); `sandbox_paths` refuses credentials (K-11); the probes run in the real harness shape and each can fail (K-13); `factory run`'s check is injected for tests (K-14).

## Purpose And Authority

This is the ninth Cycle of Wave 07 and the first of two that put workers to work (decision 1). Cycle 06 (vh-eqzn3) built the factory directory, the store, `factory setup` and a resident `factory run` that starts no worker; Cycle 06b (vh-ydygm, merged at `889cc515`) gave the dispatcher runs behind a `WorkerHost` interface that only tests implemented. This Cycle supplies the real host: the bubblewrap sandbox, the pasta network, the worker's side run inside it, a custom harness from `factory.toml`, the run's log, the bounds on what a worker returns, `factory check`'s sandbox probes, and `factory run` given its host, so that the factory runs workers for the first time. Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`) then adds the built-in harnesses, the harness home and its credential file, `factory login`, `factory follow` and the first real harness run. Cycle 06c (vh-0z35y, approved 2026-12-09) adds the rails, the actions and the operating commands.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 06b amend it: decisions 4, 6, 11, 15, 19 and 20; sections "The factory directory", "The dispatcher" (Before a run steps 3 and 4, After a run steps 1 and 2, and Cycle 06b's amendment), "Workers", "Safety rails, notices and operating commands" (`factory check`, logs, the command table), "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-WORKER-001` (the sandbox, the hidden credentials, each worker's own caches), `MH-WORKER-002` (a custom command template; its rate-limit part is Cycle 07b's), `MH-OPS-002` (the timeout, which Cycle 06c applies through this Cycle's `end`), `MH-OPS-003` (a run's log, the self-check), `MH-TRUST-001` (no key or credential reachable in a sandbox) and `MH-TRUST-003` (Linux only).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and their obligations: Cycle 06b (document `01M9BVVSK8RQ1N5RHNAC4R2MWA`: its obligations on Cycle 07, its decision 3 and its Known Limits on the exchange); Cycle 06c (document `01M9EESP3AJB4BPG6EDZWS4T8D`, approved 2026-12-09, and its comment on this ticket of 2026-12-10: obligations 1 to 3); Cycle 06 (document `01M999J779MM7KKNHYNEGR7VHZ`: no factory directory mounted and no `MANYHANDS_FACTORY_DIR`, and K-2's rule that new `factory.toml` keys arrive with the code that reads them); Cycle 05 (document `01M967SK60272SECG4R0XMZ0Y1`: obligation 9 and its decision 19); Cycle 03 (local-only registrations).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-5).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 06b |
| Ticket branch holds current main | `origin/main` `c21a5394` merged into the branch as `db157c91` on 2026-12-09 (merged, not rebased; published); Cycle 06c's comment of 2026-12-10 published it again at `8aa64923`. Task 0 merges main again |
| Dependencies | vh-eqzn3 (Cycle 06) and vh-ydygm (Cycle 06b), closed and merged (`a0905bbb`, `889cc515`). vh-pwd36 is ready |
| Shared files | Cycle 06b's `src/factory/{worker,exchange,run}.rs` and `run/after.rs`; Cycle 06's `src/factory/{config,pause,dispatcher}.rs` and `src/bin/manyhands-cli/dispatcher.rs`; `src/results.rs` and `src/repository/mutation/outcome.rs` (one code) |
| Parallel Cycle | Cycle 06c (vh-0z35y), implementation authorized 2026-12-09, edits `config.rs`, `worker.rs`'s `WorkerRun` and `RunEnd`, the store and the CLI's `factory` verbs. Its obligations on this Cycle (its comment of 2026-12-10): 1, `end(grace)` (06c's trait method if 06c merges first, this Cycle's inherent method otherwise); 2, `factory run`'s host and the `--once` and `--until-idle` flags; 3, the `HostFailure` codes unchanged. This Cycle changes `RunRequest`, `pack_worker` and the exchange's reading, and no store table. Whichever merges second merges `config.rs` and `worker.rs`, and recomputes the counts this Cycle changes (design Conventions) |
| Dependents | Cycle 07b (vh-d0s9y); Cycle 08 (vh-pv168) depends on Cycles 06c, 07 and 07b |
| Deployments | none: no factory directory on any machine has run a worker |
| Tools on the planning machine | bubblewrap 0.12.0 on `PATH` only through the Claude Code and Codex wrappers; pasta absent (fetched from nixpkgs for the experiments); `ip` present; the operator is a trusted Nix user (`/etc/nix/nix.conf:21`), so under decision 10 `factory run` refuses on this machine until that changes |

## Scope

1. **The tools and the start check** (K-1): bwrap, pasta and `ip`, the Nix daemon's trust, `sandbox_paths`, and the probes, checked once when `factory run` starts.
2. **The sandbox** (K-2, K-3): three shapes from one builder, mounting by allow-list, the environment cleared to an allow-list, the operator's uid with no capabilities and an empty keyring.
3. **The network** (K-4; RFC decision 19, decision 8).
4. **The worker's side in the sandbox** (K-5): an internal stage of `manyhands-cli`.
5. **Caches and build output** (K-6; RFC decision 20, decision 5).
6. **The sandbox host** (K-7, K-8): Cycle 06b's `WorkerHost` and `WorkerRun`, ending a run, nothing outliving a run.
7. **The returned pack** (K-9; Cycle 05's obligation 9, Cycle 06b's decision 3, decisions 2 and 9).
8. **The run's log** (K-10).
9. **A custom harness and the sandbox's paths** (K-11; decisions 12 and 13).
10. **The run's harness and the `harness_unavailable` pause** (K-12; decision 7).
11. **`factory check`** (K-13).
12. **`factory run` given its host** (K-14; decision 6).
13. **Devenv, CI and AGENTS.md** (K-15; decisions 4 and 15).
14. **Amendments** to the RFC, the PRD, the CLI contract and the skills' code list (design D-1 to D-7).
15. **Tests**: library unit tests, real-sandbox tests where the tools exist (required under Devenv), CLI rows; no new integration target and no SSH case (the ticket).

## Explicit Exclusions And Downstream Obligations

**Cycle 07b's** (vh-d0s9y): the built-in harnesses for Claude Code, Codex and OpenCode; the rate-limit patterns and reporting `RunEnd::RateLimited`; the harness home rebuilt from the skill, plugin and settings sources and the credential file from `logins/<harness>/`; a custom harness's own home variables, credential file and login command, which the RFC gives it as it gives a built-in one; `factory login` (decision 3); `factory check`'s harness, login, definition and key checks; `factory follow`; and one real harness run on a test ticket.

**Cycle 06c's** (vh-0z35y): the rails (the timeout that calls `end`, the maximum runs, stuck tickets, the backoff), `factory stop --now` (which calls `end`), the actions and notices, `factory clear`, `factory status --watch` and `--id`, and `--once` and `--until-idle` in the library.

**Cycle 08's** (vh-pv168): this project's definitions and skills, and the PRD's journeys.

**A follow-up ticket** (decision 14, filed at approval): each sandbox in its own cgroup with memory and process limits.

**This Cycle's obligations on Cycle 07b**, carried to its planning:

1. **The harness home** is `workers/<worker>/home`, emptied before each run (K-6), and `HOME` names it (K-3). The credential file is mounted in the `Harness` shape and in whatever shape 07b's `factory login` runs in; the builder's mount list (design Part B) is where it goes.
2. **Built-in harnesses** are `HarnessSpec`s the host knows beside `factory.toml`'s; whether a custom harness may take a built-in's name is 07b's to decide, and the pause's set of runnable harnesses (K-12) gains them.
3. **`factory check`** gains its checks after this Cycle's, in the same `factory_check` data.
4. **`factory follow`** reads `logs/run-<run>.log` (K-10), already free of terminal escape sequences.
5. **The Nix daemon** (decision 10): a harness that needs Nix builds needs an untrusted operator.

**Cycle 06b's obligations on this Cycle** are met as follows: `prepare_worker` and `pack_worker` in a fresh sandbox with no network, before the harness and after it, with the run's end reported (K-5, K-7); the harness cannot write `exchange/<worker>/out/run` (K-2); a `pack_out` after the dispatcher stopped first ends any harness still running for that worker (K-8); Cycle 06b's reading stays the dispatcher's, outside any sandbox (K-9 reads it there); obligation 9's bounds (K-9); and no process on the worker's side writes `exchange/<worker>/` itself or outlives its run (K-2, K-8), so the exchange's traversal stays as it is (design R-4). **Cycle 06c's obligations** 1 to 3 are met by K-8, K-14 and K-7. **Cycle 06's obligation** is met by K-2 and K-3, its K-2 rule by K-11's keys. **Cycle 05's obligation 9** by K-9.

## Departures From The RFC And The Ticket

- **The sandbox's flags.** The RFC lists `--die-with-parent --unshare-pid --unshare-ipc --new-session`; this Cycle adds a user namespace with the operator's uid and gid, every capability dropped, the UTS and cgroup namespaces and an empty session keyring (K-2), because a bwrap started by pasta's root would otherwise keep capabilities over the network namespace, and the dispatcher's keyring would be readable.
- **The Nix daemon** (decision 10). The RFC mounts "`/nix` and the Nix daemon socket"; this Cycle mounts the Nix store and profiles always, and the daemon's socket only when the daemon reports the operator untrusted. Otherwise `factory run` refuses.
- **The network needs a third tool, and more than pasta** (decision 8, design R-16). pasta refuses no destination, so the harness's network prohibits, by policy rules that `ip` adds before the sandbox starts, the IPv4 and IPv6 link-local ranges, AWS's IPv6 metadata address and every address of the host's own interfaces. A worker does not start without bwrap, pasta or `ip`.
- **A custom harness's model** (decision 12). The RFC has one argument list with `{prompt}`, `{model}` and `{worktree}`; this Cycle has `command` with `{prompt}` and `{worktree}`, and optional `model_args` with `{model}`, used only when the agent names a model.
- **The worker's side is an internal entry of `manyhands-cli`** (`--factory-worker <stage>`), not a catalog verb (design R-1).
- **The home is empty and the worker's own.** The PRD's read-only home with hidden paths becomes no home at all (design D-6).
- **The returned pack holds no deltas** (decision 2), so obligation 9's delta depth is zero rather than measured.
- **`factory check` in this Cycle checks the sandbox only**; Cycle 07b adds the rest.
- **The real harness run** in the ticket's acceptance moves to Cycle 07b (decision 1).

## Required Contract

K-1. **The tools and the start check.** bwrap, pasta and `ip` are each the first executable file of that name in an absolute entry of the dispatcher's `PATH`, found once when `factory run` (not `--dry-run`) or `factory check` starts. When the Nix daemon's socket exists, the daemon is asked whether the operator is trusted. The start check passes when the tools are found, the daemon reports the operator untrusted or there is no daemon, every `sandbox_paths` entry exists, and every probe of K-13 from `sandbox` through `link_local` passes.

K-2. **The sandbox.** Every sandbox is bubblewrap with `--die-with-parent --new-session`, a new user namespace with the operator's uid and gid and every capability dropped, new PID, IPC, UTS and (when the kernel allows) cgroup namespaces, and a new, empty session keyring; nested user namespaces stay allowed (decision 11). The `prepare` and `pack` sandboxes have a new network namespace with only loopback. Its root holds only: `/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64` and `/etc` read-only, each when it exists; the Nix store and profiles read-only, and the Nix daemon's socket only when the daemon reports the operator untrusted (decision 10); NixOS's `/run/current-system`; a private `/proc`, `/dev`, `/tmp`, `/run` and a runtime folder of mode 0700; the dispatcher's program read-only at `/run/manyhands/bin/manyhands-cli`; `factory.toml`'s `sandbox_paths` read-only at their own paths; and, at the paths they have outside, the worker's folders by shape: for `prepare`, `workers/<worker>` (writable), `exchange/<worker>/in` (read-only) and `exchange/<worker>/out` (writable); for the harness, `workers/<worker>/repo`, `data`, `home`, `build` and `cache` (writable), never `workers/<worker>` itself, and a `resolv.conf` the host writes, bound at `/etc/resolv.conf` or, when that is a link, at its target; for `pack`, `workers/<worker>` and `exchange/<worker>/in` read-only and `exchange/<worker>/out` writable. Nothing else of the operator's home or the factory directory is mounted, and the harness's sandbox has no exchange folder. The harness's working directory is the ticket's worktree.

K-3. **The environment** is cleared. From the dispatcher's environment, when set, only `PATH` (with `/run/manyhands/bin` first and relative entries dropped), `LANG`, `LANGUAGE`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES`, `TZ`, `TZDIR`, `LOCALE_ARCHIVE`, `SSL_CERT_FILE`, `NIX_SSL_CERT_FILE`, `NIX_PATH`, `USER` and `LOGNAME` pass, and `NIX_REMOTE=daemon` is set when the daemon is mounted. The host sets `HOME` (`workers/<worker>/home`), `TMPDIR`, `XDG_RUNTIME_DIR`, `MANYHANDS_DATA_DIR` (`workers/<worker>/data`), `CARGO_HOME`, `CARGO_TARGET_DIR`, `XDG_CACHE_HOME`, `npm_config_cache` (K-6) and `NO_COLOR=1`. Every other variable is absent, `SSH_AUTH_SOCK` and `MANYHANDS_FACTORY_DIR` among them.

K-4. **The network** (RFC decision 19, decision 8). The harness's sandbox runs inside pasta, started with `--config-net -t none -u none -T none -U none --no-map-gw --dns-forward 198.18.0.53`, so no port is forwarded in either direction and the gateway address is not the host. Before bubblewrap starts, the internal `net` stage, as root in pasta's namespace, adds with `ip` a policy rule prohibiting each of: `169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254/128`, and every non-loopback address of the host's interfaces as the host reads them when the run starts; the sandbox does not start when a rule fails. The sandbox's `resolv.conf` names `198.18.0.53`, which pasta forwards to the host's first nameserver. Outbound connections work; the host's services on any of its addresses, abstract Unix sockets, the link-local ranges and that metadata address are unreachable, and the harness, with no capabilities, cannot remove a rule.

K-5. **The worker's side in the sandbox.** `manyhands-cli --factory-worker <stage> [arguments]`, checked before any other parsing and in no help, catalog or inventory, runs one internal stage: `prepare` (K-6, then Cycle 06b's `prepare_worker`), `pack` (K-9's `pack_worker`), `probe` (K-13's probes) or `net` (K-4's rules, then bubblewrap). `prepare` and `pack` read the run's request as one JSON object on stdin; `probe` reads its targets the same way and writes its report as the last line of stdout. `prepare` exits 0, or 1 on failure; `pack` exits 0, 3 for `not_this_run`, or 1 when it cannot read `in/` or write `out/`; `net` exits with bubblewrap's status, or 125 when a rule fails; an unknown or missing stage exits 2, and so does every stage off Linux.

K-6. **Caches and build output** (RFC decision 20, decision 5). `workers/<worker>/build/cargo` is `CARGO_TARGET_DIR`; `workers/<worker>/cache/cargo`, `cache/xdg` and `cache/npm` are `CARGO_HOME`, `XDG_CACHE_HOME` and `npm_config_cache`. Both folders survive a worker's runs, and no other worker mounts them; the Nix store is the only store workers share. Before each run, in the `prepare` sandbox: every folder under `workers/<worker>` is made owner-writable without following links; each of `build`, `cache`, `build/cargo`, `cache/cargo`, `cache/xdg` and `cache/npm` that is not a real folder is removed and made one; `config`, `config.toml`, `credentials` and `credentials.toml` are removed from `cache/cargo`, and `.npmrc` from `cache/npm`, whatever each is, a link as a link; then the rest of `workers/<worker>` except `build` and `cache` is emptied as Cycle 06b does, and `home` is made empty. A step that fails fails `prepare`.

K-7. **The sandbox host and the run's end.** `start` returns at once, having opened the run's log and started the `prepare` sandbox; a harness the host does not know answers `harness_failed`. The run then goes on as the dispatcher asks `finished`: when `prepare` exits 0 the harness starts; when the harness's sandbox exits, `pack` starts; when `pack` exits 0 the run ends `exited` with the status pasta reported for the harness (its exit status, or 128 plus a signal's number, or bubblewrap's status when the sandbox could not run the harness). `prepare` failing ends the run `failed:prepare_failed`; the harness's sandbox failing to start, or its `net` stage's rules failing, `failed:harness_failed`; `pack` exiting 3, `failed:not_this_run`; any other `pack` failure, `failed:pack_failed`. Once ended, every asking answers the same end.

K-8. **Ending a run and what outlives it.** `end(grace)` never blocks: it ends `prepare` or `pack` at once, and sends the harness's process group SIGTERM and, at the first asking at or after `grace` on the injected clock with the harness's sandbox still there, kills the whole sandbox; when the harness's process group cannot be found, it kills the sandbox at once; a second `end` changes nothing; the run then ends as K-7 says. `pack_out` first ends any live sandbox of that worker and waits until it is gone, then runs `pack` and waits: 0 is success, 3 `not_this_run`, otherwise `pack_failed`. After any stage's outermost process exits, the host waits until that stage's process 1 is gone, up to 5 seconds, before it reports an end or starts the next stage. Every sandbox is in a process group of its own, so the terminal's Ctrl-C never reaches it, and has a parent-death signal of SIGKILL, so a dispatcher that ends, however it ends, leaves no process of a worker running.

K-9. **The returned pack** (Cycle 05's obligation 9; decisions 2 and 9). `pack_worker` writes a version 2 pack of whole objects only: every commit the worker's branches reach that the given refs do not, and every tree and blob of those commits that is not in the given commits' trees, each deflated, with a SHA-1 trailer, and stops writing beyond the exchange's pack bound. A branch is listed with its direct target, commit or not, for the guard to judge. When the worker's clone cannot be read, `pack_worker` writes an empty pack, which the dispatcher refuses and flags. Before indexing, the dispatcher's reading checks every entry of `out/pack`: a delta is refused with `pack_delta`, an object larger than 512 MiB inflated with `object_too_large`, more than 4 GiB inflated in all with `inflated_too_large`, and a malformed entry, zlib stream or trailer length with `pack_malformed`; each refusal flags the ticket with rule `exchange`. The check reads each byte once and keeps no object in memory.

K-10. **The run's log.** `logs/run-<run>.log`, mode 0600, opened without following links when the run starts. Every stage's standard error, and the harness's standard output, reach it through pipes that the host copies, removing terminal escape sequences and control characters other than newline and tab, up to 64 MiB for the run, after which one line says the log was cut. The harness cannot write the log file itself. The dispatcher writes no key material, passphrase or credential to it.

K-11. **A custom harness and the sandbox's paths** (decisions 12 and 13). `factory.toml` takes `sandbox_paths`, absolute paths, and `[harness.<name>]` tables with `command` (arguments, one holding `{prompt}`, any holding `{worktree}`) and optional `model_args` (holding `{model}`), each checked as the design's Part F lists, with the existing problem codes and the new `invalid_sandbox_path`. `invalid_sandbox_path` refuses an entry that is not absolute, has a `.` or `..` component or a control character, or that, with its links resolved, is, holds or lies in the factory directory, the operator's Manyhands data directory, the operator's home itself, a credential folder of the ticket-loop script's list, a harness login folder, or `/proc`, `/sys`, `/dev`, `/run` or `/tmp`. A harness runs as its command with `{prompt}` and `{worktree}` replaced, and, when the agent names a model and the harness has `model_args`, those with `{model}` replaced right after the program, with no shell.

K-12. **The run's harness and the pause** (decision 7). The run's request carries the agent's harness and model. An agent whose harness this machine cannot run, because `factory.toml` names no such harness or because its program is found in no folder the sandbox mounts, is paused with the reason `harness_unavailable`, reported as every other pause.

K-13. **`factory check`.** A read, Linux only, refusing `--repo`, with no options, that creates nothing under the factory directory and needs no `factory setup` (a missing `factory.toml` is no problem here). It answers `platform_unsupported` off Linux, `invalid_path` when no factory directory can be determined, `invalid_configuration` for a `factory.toml` with another problem, and otherwise `ok` with data `factory_check`: `ready`, and `checks`, each with a `name`, a `state` (`ok`, `failed`, `missing` or `skipped`) and a `reason`. The checks, in order: `bwrap`, `pasta`, `ip`, `nix_daemon`, `sandbox_paths`, `sandbox`, `network`, and, from inside the harness's sandbox shape around a scratch worker, `home`, `keys`, `agent`, `variables`, `sockets`, `loopback`, `inbound`, `link_local` and `nix_store`, as the design's Part G defines them; each probe is shown to fail where its hazard is present. `ready` is true when every check is `ok`.

K-14. **`factory run` given its host.** Unless `--dry-run`, `factory run` refuses, after its checks of the directory and its folders and before the lock, with the new code `sandbox_unavailable` (blocked, exit 3; data `factory_run`, its reason naming what failed) when K-1's start check fails (decision 6), and otherwise runs the dispatcher with the sandbox host, so workers run. `--dry-run` is unchanged and needs no tool. `--once` and `--until-idle` become available, with the same refusal, when Cycle 06c has built them in the library.

K-15. **Devenv, CI and AGENTS.md** (decisions 4 and 15). Devenv provides bubblewrap, passt and iproute2 and sets `MANYHANDS_REQUIRE_SANDBOX=1`. The Build workflow's Linux jobs install the three and allow unprivileged user namespaces where AppArmor restricts them. A test that starts a real sandbox fails when that variable is `1` and the sandbox cannot start, and is otherwise skipped with a line naming why. AGENTS.md's Development section says that the fast tier's sandbox tests need Devenv's tools and unprivileged user namespaces.

## Acceptance And Exit Evidence

Planned; nothing has been run.

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1, K-15 | `factory::sandbox_tests::tools_are_found_in_order`; `factory::check_tests::the_sandbox_hides_the_host`; the Devenv shell, the workflow's and AGENTS.md's diffs; the local gate run under Devenv | |
| A2 | K-2, K-3, K-4 (the arguments) | `factory::sandbox_tests::{the_arguments, the_environment}` | |
| A3 | K-2 to K-4, K-13 | `factory::check_tests::the_sandbox_hides_the_host` (real), and `factory::stage_tests::the_probe_sees_the_host`, which shows each probe can fail | |
| A4 | K-5 | `factory::stage_tests::stages_and_their_statuses`; the `--factory-worker` rows in `tests/cli/factory.rs` | |
| A5 | K-6 | `factory::stage_tests::the_cache_configuration_is_removed` | |
| A6 | K-7, K-10 | `factory::host_tests::a_run_and_its_stages` (real), test first, with a design checkpoint | |
| A7 | K-8 | `factory::host_tests::nothing_outlives_a_run` (real), test first, with a design checkpoint | |
| A8 | K-9 | `factory::pack_tests::{returned_objects, the_scan}`, and the named edit E-10 | |
| A9 | K-11 | `factory::config_tests::{harnesses_and_sandbox_paths, harness_commands_expand}` | |
| A10 | K-12 | `factory::pause_tests::skips_and_pauses` (E-8); the run request's fields in `factory::run_tests` (E-11) | |
| A11 | K-13 | A3; the `factory check` rows in `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`, with its golden | |
| A12 | K-14 | the `factory run` rows in `tests/cli/factory.rs` and `dispatcher_tests.rs` (`sandbox_unavailable`, `--dry-run` asking nothing), with the named edit E-12; `factory::end_to_end_tests::a_sandboxed_run_publishes` (real) | |
| A13 | Scope 14 | The amendments D-1 to D-7 | |
| A14 | AGENTS.md gates | Static gates; the fast tier under Devenv; `mutation_remote` (an arm in `src/repository/mutation/outcome.rs`) and `cli_remote` (the CLI's `factory` verbs) once each | |

## Product-Owner Decisions

Decisions 1 to 9 of 2026-12-09, answering the planning questions; decisions 10 to 15 of 2026-12-10, answering the first review:

1. **Two Cycles** (2026-12-09). This ticket keeps the sandbox, the pasta network, the host, the pack bounds, a custom harness from `factory.toml`, the run's log, `factory run`'s host and `factory check`'s sandbox probes; Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`), filed the same day, takes the built-in harnesses, the rate-limit patterns, the harness home and its credential file, `factory login`, `factory follow` and the real harness run. Chosen over one Cycle of fifteen tasks or more.
2. **The returned pack holds no deltas** (2026-12-09). The worker's side writes whole objects; the dispatcher refuses any delta and bounds the inflated size as it reads, before indexing; `flate2` becomes a direct dependency. Chosen over a scanner that allows deltas and over indexing in a limited child process.
3. **`factory login` uses sign-in flows that need no browser on the factory's machine** (2026-12-09), since the factory runs mostly on a headless server; the host's network for login was also acceptable. Cycle 07b's.
4. **Devenv and CI provide the tools, and the sandbox tests are required locally** (2026-12-09): Devenv adds them and sets the variable that makes a missing tool a failure; CI's Linux jobs install them and lift Ubuntu's restriction on user namespaces, and skip, not fail, where the sandbox still cannot start.
5. **Configuration files are removed from a worker's kept caches before each run** (2026-12-09): Cargo's `config`, `config.toml` and credentials files, and npm's `.npmrc`.
6. **`factory run` refuses to start without its tools** (2026-12-09), with a new code, before any poll; `--dry-run` still works and `factory check` reports the same.
7. **An agent whose harness this machine lacks is paused** (2026-12-09) with a new reason, rather than its runs failing and its tickets becoming stuck.
8. **Link-local addresses are blocked with `ip`** (2026-12-09), which becomes a required tool beside bwrap and pasta. Chosen over netlink code in Rust and over a Known Limit.
9. **`sha1` becomes a direct dependency** (2026-12-09), for the pack's trailer.
10. **The Nix daemon is mounted only for an untrusted operator** (2026-12-10). A trusted Nix user is root-equivalent, so the sandbox mounts the daemon's socket only when the daemon reports the operator untrusted; otherwise `factory run` refuses and `factory check` fails `nix_daemon`. On a machine like the planning one the operator leaves `trusted-users`, or runs the factory as a dedicated untrusted user, first. Chosen over never mounting the daemon, which would take Nix builds and Devenv from workers, and over a Known Limit.
11. **Nested user namespaces stay allowed** (2026-12-10), as a Known Limit, so Codex's own sandbox and this repository's sandbox tests run in a worker. Chosen over `--disable-userns`.
12. **A custom harness's model is in `model_args`** (2026-12-10), a departure from the RFC's single argument list, so an agent without a model leaves no empty argument. Chosen over `{model}` in `command` with the model required.
13. **`sandbox_paths` refuses credentials and Manyhands' data** (2026-12-10): compared with links resolved, an entry that is, holds or lies in the factory directory, the operator's Manyhands data directory, the ticket-loop script's credential folders or the harness logins is refused; toolchains under the home stay allowed. Chosen over refusing the factory directory only.
14. **No resource limits in this Cycle** (2026-12-10): a Known Limit, with a follow-up ticket for a cgroup of its own per sandbox, with memory and process limits. Chosen over `systemd-run` scopes now.
15. **AGENTS.md gains one sentence** (2026-12-10) on the fast tier's need for Devenv's tools and unprivileged user namespaces.

## Known Limits

- **No built-in harness yet.** Until Cycle 07b, an agent runs only on a custom harness of `factory.toml`; every other agent is paused `harness_unavailable`.
- **No timeout yet.** Until Cycle 06c's rails, nothing calls `end` but `pack_out`: a harness that never exits holds its worker until the dispatcher ends.
- **No resource limits** (decision 14): a sandbox shares the dispatcher's cgroup, so a harness that exhausts memory can have the dispatcher's whole scope killed (on the planning machine, systemd-oomd ends the terminal's session with it).
- **Nested user namespaces** are allowed in the sandbox (decision 11), as for any process the operator runs; the operator's supplementary groups also stay in force for files the sandbox mounts.
- **The trusted Nix user**: on a machine whose operator is a trusted Nix user, `factory run` refuses until that changes (decision 10).
- **An address the host gains during a run** (a VPN coming up) is not prohibited until the next run.
- **A harness's own failure and a sandbox that could not run it** both end `exited` with a non-zero status; the log tells them apart (design R-17).
- **A process ID reused within five seconds** of a stage's end could delay the host's wait.
- **A tool installed only under the operator's home** is absent in the sandbox unless `sandbox_paths` names it.
- **A worker's caches and build output** can carry what one of its runs planted into its later runs, never another worker's (RFC Risks); the configuration files of K-6 are removed, compiled build output is not.
- **A run that commits more than 512 MiB in one object, or 4 GiB in all,** is flagged (design R-5).
- **An upgrade of `manyhands-cli` under a running dispatcher**: the sandbox keeps mounting the program found when `factory run` started; restart the dispatcher after an upgrade.
- **A `{prompt}` that begins with `-`** may be read as an option by a custom harness; the command's author places it. A prompt over 128 KiB cannot be passed as one argument, and the run ends `harness_failed`.
- **The internal `--factory-worker` entry** can be typed by a person; it does nothing the library does not.
- **The native CI runners** may need more than the sysctl to start bwrap (design U-3); CI then skips those tests.

## Open Questions

None open. The owner answered nine on 2026-12-09 (decisions 1 to 9) and six on 2026-12-10 (decisions 10 to 15).

**Notes for other records at approval** (the planning skill's step 9): a ticket comment records decisions 8 to 15; Cycle 07b's ticket (vh-d0s9y) gets a note with the obligations above; a follow-up ticket is filed for decision 14; the Wave 07 document's Cycle 07 section gains iproute2 and the Nix daemon in its first box.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The ticket's scope is about fifteen tasks with several new mechanisms | decision | Decision 1 | The ticket |
| Planning research | libgit2 writes every delta by object ID, with no setting | decision | Decisions 2 and 9 | design F-3 |
| Planning research | Sign-in flows call back to a localhost port | decision | Decision 3 (Cycle 07b's) | `scripts/ticket-loop:419-431` |
| Planning research | No tool is in Devenv or CI | decision | Decision 4 | design F-14 |
| Planning research | The RFC leaves the caches' configuration files to planning | decision | Decision 5 | RFC Risks |
| Planning research | `factory run` without the tools; an agent whose harness is missing | decision | Decisions 6 and 7 | RFC "Workers" |
| Planning experiments | pasta cannot refuse link-local destinations | decision | Decision 8 | design F-15 2 |
| Planning experiments | bwrap run as pasta's root keeps its capabilities; SIGTERM to pasta or bwrap does not reach the harness; a killed parent leaves the sandbox running | ruling | K-2, K-8 | design F-15 2, 4, 5 |
| Planning research | `prepare_worker` and `pack_worker` are library-only; the run's request names no harness; `new` and `with_host` cannot share one `ServicePolls` | ruling | K-5 (R-1), K-12, design R-8 | design F-2, F-5, F-6 |
| Planning research | Cycle 06c and this Cycle edit the same files and interfaces | ruling | Agreed with Cycle 06c; its obligations 1 to 3 | Cycle 06c's comment on this ticket, 2026-12-10 |
| Review 1 (three reviews) | 6 Blocking, 50 Important, 40 Minor in all, overlapping, and 11 owner questions | mixed | Revision 2, each finding checked; the rows below | `review1-{source,contract,adversarial}.md` in the planning session's scratch |
| Review 1, adversarial | The Nix daemon's socket is reachable and the operator is trusted: root-equivalent | decision | Decision 10; K-1, K-2 | `/etc/nix/nix.conf:21`; the reviewer's experiment |
| Review 1, adversarial | Nested user namespaces give a harness `CAP_NET_ADMIN` in a new namespace | decision | Decision 11 | the reviewer's experiment |
| Review 1, contract | `{model}` moved out of the RFC's argument list without a departure | decision | Decision 12; Departures | RFC "Workers" |
| Review 1, contract and adversarial | `sandbox_paths` accepted `~/.ssh` and a link into the factory directory | decision | Decision 13; K-11 | design Part F |
| Review 1, adversarial | No resource limits; the sandbox shares the dispatcher's cgroup | decision | Decision 14; Known Limits | systemd-oomd's kill of the planning machine's terminal session on 2026-11-21 |
| Review 1, contract | AGENTS.md does not say the local gate needs the tools | decision | Decision 15; K-15 | AGENTS.md "Development" |
| Review 1, adversarial | pasta forwards ports bound inside to the host (`-t auto`, `-u auto`) | ruling | K-4 adds `-t none -u none`; the `inbound` probe | the reviewer's experiment |
| Review 1, all | The host's services on its other addresses, and link-local addresses through a copied `/32` route or IPv6, stay reachable | ruling | K-4's prohibit rules (design R-16) | the reviewers' experiments |
| Review 1, source and adversarial | bwrap cannot bind onto a linked `/etc/resolv.conf` | ruling | K-2 binds at the link's target | the reviewers' experiments |
| Review 1, adversarial | The dispatcher's session keyring is readable inside | ruling | K-2's empty keyring | the reviewer's experiment |
| Review 1, all | pasta reports a signal or a bwrap failure as an ordinary exit status | ruling | K-7 restated (design R-17) | design F-15 4 |
| Review 1, adversarial | Killing pasta returns before the sandbox's processes are gone | ruling | K-8's wait for process 1 | the reviewer's experiment |
| Review 1, adversarial | The harness can `chmod` its work root or leave read-only folders, and so stop every later run | ruling | K-2 mounts subfolders (R-14); K-6 makes folders writable first | the reviewer's experiment |
| Review 1, adversarial | A branch at a blob made `pack_out` fail and wait for ever; the pack stage wrote without bound | ruling | K-9 (R-18) | `src/factory/worker.rs:307`; `src/factory/run/after.rs:119-134` |
| Review 1, contract | The log kept escape sequences, against the RFC; the harness could rewrite its log | ruling | K-10's pump (R-15) | RFC "Logs and views" |
| Review 1, all | The probes ran in another shape and several could not fail | ruling | K-13: the real harness shape around a scratch worker; each probe shown to fail | design Part G |
| Review 1, source | The pause would stop every agent of the existing tests; two CLI tests would refuse; two exchange rows change their codes | ruling | Named edits E-10, E-12, E-13 | `src/factory/dispatcher_tests.rs:57, 433-449`; `src/bin/manyhands-cli/dispatcher_tests.rs:1088, 1218`; `src/factory/exchange_tests.rs` |
| Review 1, source | R-2's "one `unsafe` block" is false; more calls need it | ruling | R-2 restated: the new `unsafe` only in `process.rs` | `src/runtime.rs:29` and others |
| Review 1, source | A libtest child writes to stdout first and reads arguments after `--` as filters | ruling | The probe's report is the last line; the test stage travels in one variable | the reviewer's experiment |
| Review 1, contract | Decision 7 covered an unknown name, not a missing program | ruling | K-12 (R-19) | decision 7 |
| Review 1, contract | Counts fixed for one merge order | ruling | Counts at the merge (design Conventions) | Cycle 06c merging in parallel |
