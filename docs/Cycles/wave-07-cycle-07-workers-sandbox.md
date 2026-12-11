---
id: 01M9EHCY4KG9R1P69EP608BCEQ
title: 'Wave 07 Cycle 07: Workers In A Sandbox: The Sandbox, The Network And The Host'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07: Workers In A Sandbox: The Sandbox, The Network And The Host

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`), branch `manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 07 design](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-design.md). Plan: [Cycle 07 implementation plan](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

Status: **approved**, 2026-12-10 (decision 21): revision 5 (Cycle document `aadcf86b`, design `557fde5d`, plan `c89ff6e9`), with the approval's edits in revision 6. Revisions 1 to 3 had independent reviews and revision 4 a focused check; revisions 5 and 6 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 6a and 6b and the final review. Implementation: authorized, 2026-12-10 (decision 22). Named edits E-1 to E-12 are approved, and in advance any edit that only adds this Cycle's names, fields or rows to what a test pins; any other edit to an existing test stops for the owner. Nothing has been run.

Revision history:

- Revision 1 (Cycle document `b958a06b`, design `3b671a15`, plan `cc1b9398`): first draft, after the owner's decisions 1 to 9.
- Revision 2 (`2b96cf63`, `82c62e3b`, `b93cd30c`): three independent reviews of revision 1 (source and feasibility: 3 Blocking, 11 Important, 12 Minor; contract, consistency and completeness: 1 Blocking, 27 Important, 21 Minor, 11 owner questions; adversarial: 2 Blocking, 12 Important, 7 Minor), each finding checked before it was applied, and the owner's decisions 10 to 15.
- Revision 3: a scoped re-review of revision 2 (1 Blocking, 9 Important, 20 Minor; of revision 1's 56 Blocking and Important findings, 40 resolved, 15 partly, 1 not, as round 3 counted them) and an adversarial re-review (2 Blocking, 9 Important, 9 Minor), each finding checked before it was applied, and the owner's decisions 16 to 19. Process handling is now a table of required outcomes (K-7, K-8), test-first with design checkpoints, as the planning skill asks when a mechanism draws blockers in two rounds; the Nix daemon is opt-in (K-1, K-2); a seccomp program closes the kernel keyring (K-2); `sandbox_paths` masks the credentials inside (K-11); a pack that hangs or crashes is flagged after a deadline (K-8, K-9); the probes match the sandbox they probe and each is shown to fail (K-13).
- Revision 3 (`f2fe8807`, `f85176a1`, `d72444f1`).
- Revision 4: a scoped re-review of revision 3 (2 Blocking, 5 Important, 11 Minor) and an adversarial re-review (2 Blocking, 6 Important, 10 Minor), each finding checked before it was applied. No stage inherits the dispatcher's terminal (K-2, K-8); `end`'s results are rows of K-8, and a signal the host sends is never the worker's fault (R-24); a stage's leftover processes are killed when its outermost process exits (K-7); `pack` refuses every special file and history-changing file in the clone (K-9); credential masks come from a fixed list recomputed for each sandbox (K-11); `factory status` shows `harness_unavailable` (K-12); the probes' wording (K-13); the starting mechanism for finding a stage's processes under pasta's process namespace is corrected (design Part D). After the owner's choice, one reviewer checked only that revision 4 answers round 3.
- Revision 4 (`4811335d`, `b6f9a3e3`, `a8252865`).
- Revision 5: the focused check of revision 4 (no new Blocking; 2 Important, one of them round 3's I5 not yet resolved; 14 Minor), each finding checked before it was applied. `pack`'s private home is on the sandbox's own temporary folder, so an ended `prepare` cannot stop `pack` (K-2); the probe reads its targets from a file, so its standard input can be tested (K-5); new rows for a stage whose process 1 never appears, a stage a mask refuses, an `end` after the run's end, and `pack_out` with a live run (K-7, K-8); the stale text the check listed. Not independently reviewed.
- Revision 5 (`aadcf86b`, `557fde5d`, `c89ff6e9`) was approved by the owner (decision 21), with R-24 confirmed (decision 20), and implementation authorized (decision 22).
- Revision 6: the approval's edits only: decisions 20 to 22, the status lines and the Open Questions. Not independently reviewed.

## Purpose And Authority

This is the ninth Cycle of Wave 07 and the first of two that put workers to work (decision 1). Cycle 06 (vh-eqzn3) built the factory directory, the store, `factory setup` and a resident `factory run` that starts no worker; Cycle 06b (vh-ydygm, merged at `889cc515`) gave the dispatcher runs behind a `WorkerHost` interface that only tests implemented. This Cycle supplies the real host: the bubblewrap sandbox, the pasta network, the worker's side run inside it, a custom harness from `factory.toml`, the run's log, the bounds on what a worker returns, `factory check`'s sandbox probes, and `factory run` given its host, so that the factory runs workers for the first time. Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`) then adds the built-in harnesses, the harness home and its credential file, `factory login`, `factory follow` and the first real harness run. Cycle 06c (vh-0z35y, approved 2026-12-09) adds the rails, the actions and the operating commands.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 06b amend it: decisions 4, 6, 11, 15, 19 and 20; sections "The factory directory", "The dispatcher" (Before a run steps 3 and 4, After a run steps 1 and 2, and Cycle 06b's amendment), "Workers", "Safety rails, notices and operating commands" (`factory check`, logs, the command table), "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-WORKER-001`, `MH-WORKER-002` (a custom command template; its rate-limit part is Cycle 07b's), `MH-OPS-002` (the timeout, which Cycle 06c applies through this Cycle's `end`), `MH-OPS-003`, `MH-TRUST-001` and `MH-TRUST-003`.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and their obligations: Cycle 06b (document `01M9BVVSK8RQ1N5RHNAC4R2MWA`: its obligations on Cycle 07, its decision 3 and its Known Limits on the exchange); Cycle 06c (document `01M9EESP3AJB4BPG6EDZWS4T8D` and its comment on this ticket of 2026-12-10: obligations 1 to 3); Cycle 06 (document `01M999J779MM7KKNHYNEGR7VHZ`: no factory directory mounted and no `MANYHANDS_FACTORY_DIR`, and its K-2 rule on new `factory.toml` keys); Cycle 05 (document `01M967SK60272SECG4R0XMZ0Y1`: obligation 9 and its decision 19); Cycle 03 (local-only registrations).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-5).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 06b |
| Ticket branch holds current main | `origin/main` `c21a5394` merged into the branch as `db157c91` on 2026-12-09 (merged, not rebased; published); Cycle 06c's comment of 2026-12-10 published it again at `8aa64923`. Task 0 merges main again |
| Dependencies | vh-eqzn3 (Cycle 06) and vh-ydygm (Cycle 06b), closed and merged (`a0905bbb`, `889cc515`). vh-pwd36 is ready |
| Shared files | Cycle 06b's `src/factory/{worker,exchange,run}.rs` and `run/after.rs`; Cycle 06's `src/factory/{config,pause,dispatcher}.rs` and `src/bin/manyhands-cli/dispatcher.rs`; `src/results.rs` and `src/repository/mutation/outcome.rs` (one code) |
| Parallel Cycle | Cycle 06c (vh-0z35y), being implemented, edits `config.rs`, `worker.rs`'s `WorkerRun` and `RunEnd`, the store and the CLI's `factory` verbs. Its obligations on this Cycle (2026-12-10): 1, `end(grace)`; 2, `factory run`'s host and the `--once` and `--until-idle` flags; 3, the `HostFailure` codes unchanged. This Cycle changes `RunRequest`, `pack_worker` and the exchange's reading, and no store table. Whichever merges second merges `config.rs` and `worker.rs` and recomputes the counts this Cycle changes |
| Dependents | Cycle 07b (vh-d0s9y); Cycle 08 (vh-pv168) depends on Cycles 06c, 07 and 07b |
| Deployments | none: no factory directory on any machine has run a worker |
| Tools on the planning machine | bubblewrap 0.12.0 on `PATH` only through the harness wrappers; pasta absent (fetched for the experiments); `ip` present; the operator is a trusted Nix user, so `nix_daemon = true` would refuse here (decisions 10, 17) |

## Scope

1. **The tools and the start check** (K-1).
2. **The sandbox** (K-2, K-3): three shapes from one builder, by allow-list, the environment cleared to an allow-list, the operator's uid with no capabilities, a seccomp program closing the kernel keyring, and the Nix daemon only when opted in for an untrusted operator.
3. **The network** (K-4; RFC decision 19, decision 8).
4. **The worker's side in the sandbox** (K-5): internal stages of `manyhands-cli`.
5. **Caches and build output** (K-6; RFC decision 20, decision 5).
6. **The sandbox host** (K-7, K-8), as tables of required outcomes.
7. **The returned pack** (K-9; Cycle 05's obligation 9, Cycle 06b's decision 3, decisions 2, 9 and 16).
8. **The run's log** (K-10).
9. **A custom harness, the sandbox's paths and the Nix daemon setting** (K-11; decisions 12, 13, 17 and 19).
10. **The run's harness and the `harness_unavailable` pause** (K-12; decision 7).
11. **`factory check`** (K-13).
12. **`factory run` given its host** (K-14; decision 6).
13. **Devenv, CI and AGENTS.md** (K-15; decisions 4 and 15).
14. **Amendments** (design D-1 to D-7).
15. **Tests**: library unit tests, real-sandbox tests (required under Devenv), CLI rows; no new integration target and no SSH case.

## Explicit Exclusions And Downstream Obligations

**Cycle 07b's** (vh-d0s9y): the built-in harnesses for Claude Code, Codex and OpenCode; the rate-limit patterns and `RunEnd::RateLimited`; the harness home rebuilt from its sources and the credential file from `logins/<harness>/`; a custom harness's own home variables, credential file and login command; `factory login` (decision 3); `factory check`'s harness, login, definition and key checks; `factory follow`; one real harness run.

**Cycle 06c's** (vh-0z35y): the rails (the timeout that calls `end`, the maximum runs, stuck tickets, the backoff), `factory stop --now`, the actions and notices, `factory clear`, `factory status --watch` and `--id`, and `--once` and `--until-idle` in the library.

**Cycle 08's** (vh-pv168): this project's definitions and skills (with `nix_daemon = true` if its workers use Devenv), and the PRD's journeys.

**A follow-up ticket** (decision 14, filed at approval): each sandbox in its own cgroup with memory and process limits.

**This Cycle's obligations on Cycle 07b**: (1) the harness home is `workers/<worker>/home`, emptied before each run, and `HOME` names it; the credential file is mounted in the `Harness` shape and in whatever shape `factory login` runs in, through the builder's mount list. (2) Built-in harnesses are `HarnessSpec`s the host knows beside `factory.toml`'s; whether a custom harness may take a built-in's name is 07b's; the pause's set of runnable harnesses gains them. (3) `factory check` gains 07b's checks after this Cycle's. (4) `factory follow` reads `logs/run-<run>.log`, already free of terminal escapes. (5) A harness that needs Nix builds needs `nix_daemon = true` and an untrusted operator, and its builds reach the host's network (decision 17).

**This Cycle's note to Cycle 06c**: a bwrap that cannot set its sandbox up, or a harness program missing inside it, ends the run `exited` with a non-zero status, not a `HostFailure`, so 06c's backoff does not apply and its rails count the run as one without progress (design R-17; the pause of K-12 catches the common case before a run).

**Cycle 06b's obligations on this Cycle** are met: `prepare_worker` and `pack_worker` in fresh sandboxes with no network, with the run's end reported (K-5, K-7); the harness cannot write `exchange/<worker>/out/run` (K-2); a `pack_out` after the dispatcher stopped first ends any harness still running for that worker (K-8); Cycle 06b's reading stays the dispatcher's (K-9); obligation 9's bounds (K-9); no process on the worker's side writes `exchange/<worker>/` itself or outlives its run (K-2, K-8; design R-4). **Cycle 06c's obligations** 1 to 3 by K-8, K-14 and K-7. **Cycle 06's obligation** by K-2 and K-3, its K-2 rule by K-11. **Cycle 05's obligation 9** by K-9.

## Departures From The RFC And The Ticket

- **The sandbox's flags.** The RFC lists `--die-with-parent --unshare-pid --unshare-ipc --new-session`; this Cycle adds a user namespace with the operator's uid and gid, every capability dropped, the UTS and cgroup namespaces, a new session keyring and a seccomp program refusing the keyring calls (K-2; decision 18).
- **The Nix daemon** (decisions 10 and 17). The RFC mounts "`/nix` and the Nix daemon socket"; this Cycle mounts the Nix store and profiles always, and the daemon's socket only when `factory.toml` says `nix_daemon = true` and the daemon reports the operator untrusted.
- **The network needs a third tool, and more than pasta** (decision 8, design R-16): prohibit rules, added with `ip` before the sandbox starts, for the link-local ranges, two metadata addresses and every address of the host.
- **A custom harness's model** (decision 12): `command` with `{prompt}` and `{worktree}`, and optional `model_args` with `{model}`.
- **The worker's side is internal stages of `manyhands-cli`** (`--factory-worker <stage>`), not a catalog verb (design R-1).
- **The home is empty and the worker's own**; the PRD's read-only home with hidden paths becomes no home at all (design D-6).
- **The returned pack holds no deltas** (decision 2); obligation 9's delta depth is zero.
- **A pack the worker's clone makes impossible, or that hangs or crashes, flags the ticket** (decision 16) where Cycle 06b waited.
- **`factory check` checks the sandbox only** in this Cycle; **the real harness run** moves to Cycle 07b (decision 1).

## Required Contract

K-1. **The tools and the start check.** bwrap, pasta and `ip` are each the first executable file of that name in an absolute entry of the dispatcher's `PATH`, found when `factory run` (not `--dry-run`) or `factory check` starts. When `factory.toml` says `nix_daemon = true` and the Nix daemon's socket exists, the daemon is asked whether the operator is trusted. The start check passes when the tools are found, `nix_daemon` is false or the daemon reports the operator untrusted, every allowed `sandbox_paths` entry exists, and every check of K-13 from `sandbox` through `nix_store` passes, all within 60 seconds.

K-2. **The sandbox.** Every sandbox is bubblewrap with `--die-with-parent --new-session`, a new user namespace with the operator's uid and gid and every capability dropped, new PID, IPC, UTS and (when the kernel allows) cgroup namespaces, a new session keyring, and a seccomp program that refuses `keyctl`, `add_key` and `request_key` with `EPERM` and every system call of an unexpected architecture (decision 18); nested user namespaces stay allowed (decision 11). The `prepare` and `pack` sandboxes have a new network namespace with only loopback. Its root holds only: `/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64` and `/etc` read-only when they exist; the Nix store and profiles read-only; the Nix daemon's socket only under K-1's condition (decisions 10 and 17); NixOS's `/run/current-system`; a private `/proc`, `/dev`, `/tmp`, `/run` and an empty runtime folder of mode 0700; the dispatcher's program read-only at `/run/manyhands/bin/manyhands-cli`; the allowed `sandbox_paths` read-only at their own paths, with the credential files inside them covered (decision 19); and the worker's folders by shape, at the paths they have outside: for `prepare`, `workers/<worker>` (writable), `exchange/<worker>/in` (read-only) and `exchange/<worker>/out` (writable); for the harness, `workers/<worker>/repo`, `data`, `home`, `build` and `cache` (writable), never `workers/<worker>` itself, and a `resolv.conf` the host writes, bound at `/etc/resolv.conf`'s resolved target; for `pack`, `workers/<worker>` and `exchange/<worker>/in` read-only, `exchange/<worker>/out` writable, and an empty private home on the sandbox's own temporary folder, not under `workers/<worker>`. Nothing else of the operator's home or the factory directory is mounted, and the harness's sandbox has no exchange folder. The harness's working directory is the ticket's worktree. No stage inherits the dispatcher's terminal: every stage's standard input is `/dev/null`, and its standard output and error are pipes the host drains into the run's log (the probe's standard output, its report, excepted).

K-3. **The environment** is cleared. From the dispatcher's environment, when set, only `PATH` (with `/run/manyhands/bin` first and relative entries dropped), `LANG`, `LANGUAGE`, `LC_ALL`, `LC_CTYPE`, `LC_MESSAGES`, `TZ`, `TZDIR`, `LOCALE_ARCHIVE`, `SSL_CERT_FILE`, `NIX_SSL_CERT_FILE`, `NIX_PATH`, `USER` and `LOGNAME` pass, with `NIX_REMOTE=daemon` when the daemon is mounted. The host sets `HOME` (`workers/<worker>/home`), `TMPDIR`, `XDG_RUNTIME_DIR`, `MANYHANDS_DATA_DIR` (`workers/<worker>/data`), `CARGO_HOME`, `CARGO_TARGET_DIR`, `XDG_CACHE_HOME`, `npm_config_cache` (K-6) and `NO_COLOR=1`. Every other variable is absent.

K-4. **The network** (RFC decision 19, decision 8). The harness's sandbox runs inside pasta, started with `--config-net -t none -u none -T none -U none --no-map-gw --dns-forward 198.18.0.53`, so no port is forwarded either way and the gateway address is not the host. Before bubblewrap starts, as root in pasta's namespace, policy rules prohibit `169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254/128`, `100.100.100.200/32` and every non-loopback address of the host's interfaces as read when the run starts (IPv6 rules only where the namespace has IPv6); a failure to read the addresses or to add a rule ends the run `failed:harness_failed` before the harness starts. The sandbox's `resolv.conf` names `198.18.0.53`, which pasta forwards to the host's first nameserver. Outbound connections work; the host's services on any of its addresses, abstract Unix sockets, the link-local ranges and those metadata addresses are unreachable, and the harness cannot remove a rule.

K-5. **The worker's side in the sandbox.** `manyhands-cli --factory-worker <stage> [arguments]`, checked before any other parsing and in no help, catalog or inventory, runs one internal stage: `launch` (adds K-4's rules when given, then executes bubblewrap with its descriptors), `prepare` (K-6, then Cycle 06b's `prepare_worker`), `pack` (K-9's `pack_worker`) or `probe` (K-13's probes). `prepare` and `pack` read the run's request from `exchange/<worker>/in/request`, which the host writes; `probe` reads its targets from a file the host names in its arguments and writes its report as the last line of stdout. `prepare` exits 0, or 1 on failure; `pack` exits 0 (an empty pack for a worker's fault), 3 for `not_this_run`, or 1 when it cannot read `in/` or write `out/`; `launch` exits with bubblewrap's status, or 125 after writing its failure marker outside the sandbox; an unknown or missing stage exits 2, and so does every stage off Linux.

K-6. **Caches and build output** (RFC decision 20, decision 5). `workers/<worker>/build/cargo` is `CARGO_TARGET_DIR`; `cache/cargo`, `cache/xdg` and `cache/npm` are `CARGO_HOME`, `XDG_CACHE_HOME` and `npm_config_cache`. Both survive a worker's runs, and no other worker mounts them; the Nix store is the only store workers share. Before each run, in the `prepare` sandbox, walking without following links and without holding a descriptor per level: every folder under `workers/<worker>` is given `u+rwx`; each of `build`, `cache`, `build/cargo`, `cache/cargo`, `cache/xdg` and `cache/npm` that is not a real folder is removed and made one; `config`, `config.toml`, `credentials` and `credentials.toml` are removed from `cache/cargo`, and `.npmrc` from `cache/npm`, a link as a link; the rest of `workers/<worker>` except `build` and `cache` is emptied, and `home` made empty. A step that fails fails `prepare`.

K-7. **The run's stages and its end.** Required outcomes, each a row of Task 6a's real-sandbox table:

| Situation | Required outcome |
| --- | --- |
| `start` with a harness the host does not know | `failed:harness_failed`, nothing started |
| `start` | returns at once, having written the request, opened the log and started `prepare` |
| a stage's outermost process exits | any process left in that stage's process group is killed, and the stage is complete only when all its processes are gone (for a stage whose process 1 never appeared, when its outermost process is reaped and its group killed) |
| a mask (K-11) refuses a stage before it is spawned | that stage fails as if it had failed itself: `failed:prepare_failed`, `failed:harness_failed` or `failed:pack_failed`; the log names the reason without a path |
| `prepare` exits 0, no `end` asked | the harness starts once `prepare` is complete |
| `prepare` exits otherwise | `failed:prepare_failed` |
| pasta cannot start, the host cannot read its addresses, or the harness's `launch` fails its rules or its descriptors | `failed:harness_failed`; the harness never ran |
| the `launch` of `prepare` or `pack` fails its descriptors | that stage fails: `failed:prepare_failed`, or `failed:pack_failed` |
| the harness's sandbox exits with status `s` (the harness's, 128 plus a signal's number, or bubblewrap's own) | `pack` starts once the harness's processes are all gone; the run ends `exited:s` when `pack` succeeds |
| `pack` exits 3 | `failed:not_this_run` |
| `pack` cannot read `in/` or write `out/` | `failed:pack_failed` |
| `pack` is ended by a signal the host did not send, or by its deadline | the worker's fault: an empty pack in `out/`, the run ends as if `pack` succeeded, and the dispatcher flags the ticket (R-24) |
| any end | every later asking answers the same end; it is reported only after the last stage's processes are all gone |

K-8. **Ending a run and what outlives it.** Required outcomes, each a row of Task 6b's real-sandbox table:

| Situation | Required outcome |
| --- | --- |
| `end(grace)` at any stage | returns at once, without waiting for anything |
| `end` during `prepare` | `prepare` is killed; no later stage starts; the run ends `failed:prepare_failed`; the dispatcher's `pack_out` then finds no `out/run` and answers `not_this_run` |
| `end` during `pack` | `pack` is killed; the run ends `failed:pack_failed`, not the worker's fault (R-24), and the dispatcher's `pack_out` packs again |
| `end` while the harness runs | the harness's processes get SIGTERM; any still there at the first asking after `grace` (on the injected clock) are killed with the whole sandbox; then `pack` runs as after any harness, and the run ends `exited` with pasta's status (C06c obligation 1) |
| `end` before the harness's processes exist | the harness's sandbox is killed at once; then `pack` runs, and the run ends `exited` with pasta's status |
| a second `end`, or an `end` after the run has ended | changes nothing |
| `pack_out` with a run of that worker still live | that run is ended without its own `pack` stage, and its processes are all gone before `pack_out`'s one `pack` starts |
| `pack_out` | runs `pack` and returns success, `not_this_run` or `pack_failed` as K-7 has them, within a deadline of 10 minutes after which `pack` is the worker's fault |
| the dispatcher ends, however (Ctrl-C twice, SIGKILL, a crash) | no process of any worker remains |
| the terminal's Ctrl-C | reaches no sandbox |
| a stage reads its standard input, or writes to it | it reads end-of-file; nothing reaches the dispatcher's terminal |
| the host is dropped | every live sandbox is killed and reaped |

K-9. **The returned pack** (Cycle 05's obligation 9; decisions 2, 9 and 16). `pack_worker` writes a version 2 pack of whole objects: every commit the worker's branches reach that the given refs do not, and every tree and blob of those commits not in the given commits' trees, each deflated, with a SHA-1 trailer; branches are listed with their direct targets. A tree deeper than 128, an object that cannot be read, a branch name that is not a valid UTF-8 ref name, or the pack's own bounds (objects, one object's and the total inflated size, bytes written) are the worker's fault: `pack_worker` then writes an empty pack. Before indexing, the dispatcher's reading checks every entry of `out/pack`: a delta is refused with `pack_delta`, an object larger than 512 MiB inflated with `object_too_large`, more than 4 GiB inflated in all with `inflated_too_large`, and a malformed entry, stream or trailer, or an empty pack, with `pack_malformed`; each refusal flags the ticket with rule `exchange`. The reading holds no object in memory. Before opening the clone, `pack` walks its `.git` folder (bounded, without following links) and treats as the worker's fault any entry that is not a regular file or a folder, any `shallow`, `info/grafts`, `objects/info/alternates`, `objects/info/commit-graph` or `commit-graphs`, `commondir` or `gitdir`, and any `include` or `includeIf` in its configuration; its deadline bounds whatever else could make it wait.

K-10. **The run's log.** `logs/run-<run>.log`, mode 0600, created without following links when the run starts. Every stage's standard error and the harness's standard output reach it through pipes the host copies, removing terminal escape sequences and C0 and C1 control characters other than newline and tab, up to 64 MiB for the run, after which one line says the log was cut. The harness cannot write the log file itself. The dispatcher writes no key material, passphrase or credential to it.

K-11. **`factory.toml`'s new keys** (decisions 12, 13, 17 and 19). `nix_daemon` (a boolean, false by default); `sandbox_paths`, absolute paths; and `[harness.<name>]` tables with `command` (arguments, one holding `{prompt}`, any holding `{worktree}`) and optional `model_args` (holding `{model}`), each checked as the design's Part F lists, with the existing problem codes and the new `invalid_sandbox_path`. With its links resolved, a `sandbox_paths` entry is refused when it is, holds or lies in the factory directory, the operator's Manyhands data directory, a credential or harness-login folder of the design's list, or `/proc`, `/sys`, `/dev`, `/run` or `/tmp`, or when it is or holds the operator's home (an entry under the home is allowed). Inside an allowed entry, the credential files of a fixed list of names (design Part F), looked for again whenever a sandbox starts, are covered with an empty file; one of those names that exists as anything but a regular file makes that sandbox fail to start, as K-7 says for its stage. A harness runs as its command with `{prompt}` and `{worktree}` replaced, and, when the agent names a model and the harness has `model_args`, those with `{model}` replaced right after the program, with no shell.

K-12. **The run's harness and the pause** (decision 7). The run's request carries the agent's harness and model. When the dispatcher is given the set of harnesses this machine can run (the CLI always gives it), an agent whose harness is not in it, because `factory.toml` names no such harness or because its program is found in no folder the sandbox mounts, is paused with the reason `harness_unavailable`, reported as every other pause, `factory run --dry-run` and `factory status` included.

K-13. **`factory check`.** A read, Linux only, refusing `--repo`, with no options, that creates nothing under the factory directory and needs no `factory setup`. It answers `platform_unsupported` off Linux, `invalid_path` when no factory directory can be determined, `invalid_configuration` for a `factory.toml` problem other than a missing file, and otherwise `ok` with data `factory_check`: `ready`, and `checks`, each with a `name`, a `state` (`ok`, `failed`, `missing` or `skipped`) and a `reason` that names no path under the operator's home. The checks, in order: `bwrap`, `pasta`, `ip`, `nix_daemon`, `sandbox_paths`, `sandbox`, `network`, and, from inside the harness's sandbox shape around a scratch worker, `home`, `keys`, `agent`, `variables`, `sockets`, `keyring`, `terminal`, `loopback`, `inbound`, `link_local` and `nix_store`, as the design's Part G's table defines them; each probe is shown to fail where its hazard is present, outside any sandbox and in a deliberately weakened one. `ready` is true when every check is `ok`.

K-14. **`factory run` given its host.** Unless `--dry-run`, `factory run` refuses, after its checks of the directory and its folders and before the lock, with the new code `sandbox_unavailable` (blocked, exit 3; data `factory_run`, its reason naming the failed check) when K-1's start check fails (decision 6), and otherwise runs the dispatcher with the sandbox host and the set of runnable harnesses, so workers run. `--dry-run` needs no tool and shows the same pauses. `--once` and `--until-idle` become available, with the same refusal, when Cycle 06c has built them in the library.

K-15. **Devenv, CI and AGENTS.md** (decisions 4 and 15). Devenv provides bubblewrap, passt and iproute2 and sets `MANYHANDS_REQUIRE_SANDBOX=1`; the Build workflow's Linux jobs install the three and allow unprivileged user namespaces where AppArmor restricts them; a test that starts a real sandbox fails when that variable is `1` and the sandbox cannot start, and is otherwise skipped with a line naming why; AGENTS.md's Development section says the fast tier's sandbox tests need Devenv's tools and unprivileged user namespaces.

## Acceptance And Exit Evidence

Run on the ticket branch on 2026-12-10 and 2026-12-11; every task reviewed on the most capable model, then a final review in two halves, one fix wave and its re-review. Test names, counts and rulings are in the execution ledger.

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1, K-15 | `factory::sandbox_tests::tools_are_found_in_order`; `factory::check_tests::the_sandbox_hides_the_host`; the Devenv shell, the workflow's and AGENTS.md's diffs; the local gate under Devenv | Met: the tools' table, the real check, the Devenv shell, the workflow and AGENTS.md (with the loop's `/dev/net/tun`), the local gate under Devenv (A14). |
| A2 | K-2, K-3, K-4 (the arguments) | `factory::sandbox_tests::{the_arguments, the_environment, the_seccomp_program}` | Met: the three tables, every command line pinned whole; the seccomp program run through the test's own BPF interpreter. |
| A3 | K-2 to K-4, K-13 | `factory::check_tests::{the_sandbox_hides_the_host, a_weakened_sandbox_shows_its_hazards}` (real) and `factory::stage_tests::the_probe_sees_the_host` | Met: the real check shows every hazard hidden, the weakened sandbox shows each one, and each check is shown to fail. |
| A4 | K-5 | `factory::stage_tests::stages_and_their_statuses`; the `--factory-worker` rows in `tests/cli/factory.rs` | Met, with `pack`'s exit 4 (amendment A-2); `--factory-worker` CLI rows `factory_worker_probe_reports_as_its_last_line` and `factory_worker_nonsense_exits_2`. |
| A5 | K-6 | `factory::stage_tests::the_cache_configuration_is_removed` | Met. |
| A6 | K-7, K-10 | `factory::host_tests::a_run_and_its_stages` (real), K-7's table, test first, with a design checkpoint | Met: 33 rows in real sandboxes, red first; design checkpoint `the_design_checkpoint` (F-15 1 to 3 and 6 to 10, U-6, U-7); completion by the outermost process's group (A-3). |
| A7 | K-8 | `factory::host_tests::nothing_outlives_a_run` (real), K-8's table, test first, with a design checkpoint | Met: 18 rows, red first (four pin Task 6a's behaviour, three shown red by mutation); checkpoint rows for F-15 4 and 5 and U-4. |
| A8 | K-9 | `factory::pack_tests::{returned_objects, the_scan}`; `factory::stage_tests::stages_and_their_statuses`; E-10 | Met, with the depth bound's stored-height arm pinned in the fix wave. |
| A9 | K-11 | `factory::config_tests::{harnesses_and_sandbox_paths, harness_commands_expand}` | Met, with an entry holding the Nix daemon's socket refused when `nix_daemon` is false (fix wave). |
| A10 | K-12 | `factory::pause_tests::skips_and_pauses` (E-8); the request's fields in `factory::worker_tests` (E-11) | Met. |
| A11 | K-13 | A3; the `factory check` rows in `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`, with its golden | Met: 18 checks in order with their skips, the Nix trust query (U-5: trusted on the planning machine), the golden. |
| A12 | K-14 | the `factory run` rows in `tests/cli/factory.rs` and `dispatcher_tests.rs`, with E-12; `factory::end_to_end_tests::a_sandboxed_run_publishes` (real) | Met: the `sandbox_unavailable` rows before the lock, the golden, E-12; the end-to-end row's exact name is `factory::end_to_end_tests::sandboxed::a_sandboxed_run_publishes` (about 4 s; bound 300 s for the fast tier's load). |
| A13 | Scope 14 | The amendments D-1 to D-7 | Met: D-1 to D-7, reviewed against the code twice. |
| A14 | AGENTS.md gates | Static gates; the fast tier under Devenv; `mutation_remote` (an arm in `src/repository/mutation/outcome.rs`) and `cli_remote` (the CLI's `factory` verbs) once each | Static gates clean. Fast tier at `a29ca8ff`: 7,135 passed, 5 failed of 7,141 in 137 min; the five pass alone: the four desktop scheduler tests known to fail under load, and the end-to-end row, which ran past its 60 s bound under load (raised to 300 s in `5484468a`). `mutation_remote` at `5484468a`: 811 SSH cases passed (52 min); `cli_remote`: 167 passed (13 min). |

## Product-Owner Decisions

Decisions 1 to 9 of 2026-12-09, answering the planning questions; decisions 10 to 15 of 2026-12-10, answering the first review; decisions 16 to 19 of 2026-12-10, answering the second; decisions 20 to 22 of 2026-12-10, the approval:

1. **Two Cycles** (2026-12-09). This ticket keeps the sandbox, the pasta network, the host, the pack bounds, a custom harness, the run's log, `factory run`'s host and `factory check`'s sandbox probes; Cycle 07b (vh-d0s9y), filed the same day, takes the built-in harnesses, the rate-limit patterns, the harness home and its credential file, `factory login`, `factory follow` and the real harness run.
2. **The returned pack holds no deltas** (2026-12-09); `flate2` becomes a direct dependency.
3. **`factory login` uses sign-in flows that need no browser on the factory's machine** (2026-12-09); the host's network for login was also acceptable. Cycle 07b's.
4. **Devenv and CI provide the tools; the sandbox tests are required locally** (2026-12-09); CI's Linux jobs install them, lift Ubuntu's restriction, and skip where the sandbox still cannot start.
5. **Configuration files are removed from a worker's kept caches before each run** (2026-12-09).
6. **`factory run` refuses to start without its tools** (2026-12-09), with a new code, before any poll; `--dry-run` still works.
7. **An agent whose harness this machine lacks is paused** (2026-12-09) with a new reason.
8. **Link-local addresses are blocked with `ip`** (2026-12-09), a required tool beside bwrap and pasta.
9. **`sha1` becomes a direct dependency** (2026-12-09).
10. **The Nix daemon only for an untrusted operator** (2026-12-10): a trusted Nix user is root-equivalent; with the daemon in use, `factory run` refuses and `factory check` fails `nix_daemon` for a trusted operator.
11. **Nested user namespaces stay allowed** (2026-12-10), as a Known Limit.
12. **A custom harness's model is in `model_args`** (2026-12-10), a departure from the RFC's single argument list.
13. **`sandbox_paths` refuses credentials and Manyhands' data** (2026-12-10), compared with links resolved; toolchains under the home stay allowed.
14. **No resource limits in this Cycle** (2026-12-10): a Known Limit, with a follow-up ticket.
15. **AGENTS.md gains one sentence** (2026-12-10) on the fast tier's need for Devenv's tools and user namespaces.
16. **A pack step that hangs or crashes flags the ticket** (2026-12-10). `pack` has a private empty home, checks the clone's control files before opening it, and has a deadline of 10 minutes; a `pack` that hits the deadline or that a signal ends is the worker's fault, and the empty pack it leaves is refused and flagged. Only a failure to read `in/` or write `out/` stays a `pack_failed` wait. Chosen over a deadline that still waits. (Revision 4, design R-24: "a signal" here is one the host did not send; a `pack` the host ends through `end` is not the worker's fault.)
17. **The Nix daemon is opt-in per machine** (2026-12-10): mounted only when `factory.toml` says `nix_daemon = true` and decision 10's condition holds; turning it on accepts, as a Known Limit, that Nix builds (fixed-output derivations) reach the host's network. Chosen over decision 10 alone and over never mounting it.
18. **A seccomp program closes the kernel keyring** (2026-12-10): `keyctl`, `add_key` and `request_key` answer `EPERM` in every sandbox, built for x86_64 and aarch64, test-first with a design checkpoint. Chosen over a Known Limit.
19. **Credential files inside `sandbox_paths` are masked** (2026-12-10) with an empty file or folder, as the ticket-loop script hides paths; `factory check` lists them. Chosen over leaving them to the operator.
20. **R-24 confirmed** (2026-12-10): decision 16's "a signal" is one the host did not send, so a `pack` that Cycle 06c's timeout or `factory stop --now` ends is not the worker's fault, and an ended run packs out as after any run.
21. **Approval** (2026-12-10). The owner approved the three documents at revision 5, the named edits E-1 to E-12 and in advance any edit that only adds this Cycle's names, fields or rows to what a test pins (each logged in the execution ledger), and subagent-driven execution, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 6a and 6b and the final review. Cycle 07b waits on this Cycle; Cycle 06c is close to merging.
22. **Implementation authorized** (2026-12-10).
23. **At the review** (2026-12-11): containers and virtual machines on the host's own bridges stay reachable from the harness's sandbox, so that tools such as testcontainers work (a specific allow for Docker itself may come later); `scripts/ticket-loop`'s box binds `/dev/net/tun` (ruling 10-3) until Cycle 08 (vh-pv168) retires the loop; the PRD keeps its dated note without a version bump; the inherited-descriptor follow-up is filed as vh-vcc7m, low priority; the documents and the implementation are approved, and the ticket is approved to close.
24. **Host-failure routing at the merge with Cycle 06c** (2026-12-11, decided in Cycle 06c's session): `failed:harness_failed` counts as the host failing to start the run (06c's `host_failed` backoff; no run and no `no_commits` charged to the ticket); `pack_failed` stays a run; `prepare_failed` stays a host failure. Cycle 07 merges first and Cycle 06c applies this with the rest of the merge checklist in the execution ledger, including the Known Limit on R-17 below.

## Known Limits

- **No built-in harness yet**: until Cycle 07b, an agent runs only on a custom harness; every other agent is paused `harness_unavailable`.
- **No timeout yet**: until Cycle 06c's rails, nothing calls `end` but `pack_out`, so a harness that never exits holds its worker until the dispatcher ends. Lifted on 2026-12-11 by the merge with Cycle 06c (`1ea4ff19`): its rails end a run after `run_timeout_minutes` and at `factory stop --now`, through this Cycle's `end`.
- **No resource limits** (decision 14): a sandbox shares the dispatcher's cgroup; a harness that exhausts memory can have the dispatcher's scope killed (on the planning machine, the terminal's session).
- **Nested user namespaces** are allowed (decision 11); the operator's supplementary groups stay in force for mounted files.
- **The Nix daemon, when opted in** (decision 17), runs fixed-output builds on the host's network; a trusted operator cannot opt in (decision 10).
- **Tailnet and VPN peers**, and an address the host gains during a run, are reachable from a sandbox, as any network host is (design R-16).
- **In the harness's sandbox, a bwrap that cannot set up, or a missing harness program,** ends the run `exited` with a non-zero status (design R-17), which Cycle 06c's rails count as a run without progress; in `prepare` and `pack` it ends `prepare_failed` or `pack_failed`.
- **A folder tree too deep to remove** makes the worker's runs end `prepare_failed` until the operator removes `workers/<worker>`.
- **A tool installed only under the home** is absent unless `sandbox_paths` names it; credential files of unknown names inside a `sandbox_paths` entry are not masked.
- **A worker's caches and build output** can carry what one of its runs planted into its later runs, never another worker's (RFC Risks).
- **A run that commits more than 512 MiB in one object, or 4 GiB in all,** is flagged (design R-5).
- **An upgrade of `manyhands-cli` under a running dispatcher**: new sandboxes mount the program at its path, which may then be the new version while the dispatcher is the old one; restart the dispatcher after an upgrade.
- **A `{prompt}` that begins with `-`** may be read as an option by a custom harness; a prompt over 128 KiB cannot be one argument, and the run ends `harness_failed`; the prompt is visible in the process list of the machine.
- **The internal `--factory-worker` entry** can be typed by a person; it does nothing the library does not.
- **The native CI runners** may need more than the sysctl (design U-3); CI then skips those tests.
- **`/proc/keys`** inside a sandbox still lists the names of the operator's keyrings and keys; their contents are closed by the seccomp program (decision 18).
- **A credential file of a name not on the fixed list**, a credential folder reached through a bind-mount alias (as NixOS's `/persist` can make), and a socket inside a `sandbox_paths` entry are not masked or refused.
- **The Nix daemon's trust is read when `factory run` starts**: a change to `trusted-users` while it runs, and the daemon's own `sandbox` setting, are not seen; `factory check` reports the trust (design R-25).
- **A machine suspended for more than ten minutes during a `pack`**, or a `pack` the system's out-of-memory killer ends, is counted as the worker's fault and flagged.
- **The sandbox's `resolv.conf`** names only the forwarder 198.18.0.53, which pasta forwards over IPv4 to the host's first nameserver; a `/etc/resolv.conf` that is a link through `/run` or `/var/run` was read correctly in Task 6a's checkpoint with constructed links, but was not tried on a systemd-resolved machine, and a host whose first nameserver is IPv6 was not tried.
- **A pasta ended within milliseconds of its start**, before `launch` has set its own parent-death signal, can leave `launch` and the sandbox it then starts running without the dispatcher; K-8's "no process of any worker remains" excepts that window.
- **Containers and virtual machines on the host's own bridges** (docker0, virbr0, podman and the like) are reachable from the harness's sandbox, by the owner's choice (decision 23), so that tools such as testcontainers work: only the host's own addresses and the fixed ranges are prohibited.
- **A descriptor the dispatcher inherited without close-on-exec** reaches the `prepare` and `pack` sandboxes, which run only the dispatcher's own code; the harness's are closed by pasta (pinned). Closing them in `launch` needs a new call under R-2 (follow-up vh-vcc7m, low priority).
- **`factory status` judges the runnable harnesses** from its own `PATH` and home, not the running dispatcher's.
- **A primary whose tree is deeper than 128, or holds a tree object over 512 MiB,** has every run flagged (rulings 2-2 and the fix wave's size check).

## Open Questions

None. The owner answered nine on 2026-12-09 and ten on 2026-12-10 (decisions 10 to 19), confirmed R-24 (decision 20), approved the documents, the named test edits and the execution method (decision 21), and authorized implementation (decision 22).

**Notes for other records at approval** (the planning skill's step 9): a ticket comment records decisions 8 to 19; Cycle 07b's ticket (vh-d0s9y) gets a note with the obligations above; Cycle 06c's planning gets the note above; a follow-up ticket is filed for decision 14; the Wave 07 document's Cycle 07 section gains iproute2, the seccomp program and the Nix daemon setting in its boxes.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research and experiments | The scope, libgit2's deltas, logins, the tools, the caches' configuration, missing tools and harnesses, link-local destinations | decision | Decisions 1 to 9 | design F-3, F-14, F-15 |
| Planning experiments | bwrap run as pasta's root keeps capabilities; signals; a killed parent | ruling | K-2, K-8 | design F-15 2, 4, 5 |
| Planning research | The worker's side is library-only; the request names no harness; `new` and `with_host` cannot share one `ServicePolls` | ruling | K-5 (R-1), K-12, design R-8 | design F-2, F-5, F-6 |
| Planning research | Cycle 06c edits the same files and interfaces | ruling | Its obligations 1 to 3; the note to it | Cycle 06c's comment on this ticket, 2026-12-10 |
| Review 1 (three reviews) | 6 Blocking, 50 Important, 40 Minor, 11 owner questions | mixed | Revision 2, each finding checked; decisions 10 to 15 | `review1-{source,contract,adversarial}.md` in the planning session's scratch |
| Review 2, scoped | 1 Blocking, 9 Important, 20 Minor; of review 1's 56 Blocking and Important, 40 resolved, 15 partly, 1 not | mixed | Revision 3 | `review2-scoped.md` |
| Review 2, adversarial | 2 Blocking, 9 Important, 9 Minor | mixed | Revision 3; decisions 16 to 19 | `review2-adversarial.md` |
| Review 2, adversarial | A FIFO in the clone hangs `pack`, and `pack_out` blocks the dispatcher for ever; crashes loop as `pack_failed` | decision | Decision 16; K-8, K-9 | the reviewer's experiment; `src/factory/run/after.rs:87, 164` |
| Review 2, adversarial | Nix fixed-output builds run on the host's network | decision | Decision 17; K-1, K-2 | the Nix manual |
| Review 2, adversarial | A new session keyring does not hide the operator's keys | decision | Decision 18; K-2 | the reviewer's experiment |
| Review 2, adversarial | Credentials inside allowed `sandbox_paths` | decision | Decision 19; K-11 | `~/.cargo/credentials.toml` |
| Review 2, scoped | Three probes contradicted the sandbox they probe, so the start check would refuse everywhere | ruling | K-13's table (design Part G) | design Part B |
| Review 2, both | `end` blocked and could be lost during `prepare`; process 1 was taken from the wrong process; a pasta killed before `launch` executed bwrap left the harness running | ruling | K-7 and K-8 as outcome tables, test-first; the `launch` stage, `--info-fd` and the parent-death signal of `launch` as the starting mechanism | the reviewers' experiments |
| Review 2, adversarial | Deep trees and read-only folders stop a worker; libgit2's recursion crashes `pack` | ruling | K-6's iterative walk and `u+rwx`; K-9's depth bound | the reviewer's reading of `std`'s `remove_dir_all` |
| Review 2, both | `sandbox_paths`' refusal wording; probes that pass with their hazard; `IpNet`; the harness set's place; unsafe outside `process.rs`; a FIFO request pipe; the 125 status forgeable | ruling | K-11, K-13, design Parts B to H, R-2, R-17 | `review2-*.md` |
| Review 3, scoped | 2 Blocking, 5 Important, 11 Minor; it also corrected the earlier count of round 1's findings | mixed | Revision 4 | `review3-scoped.md` |
| Review 3, adversarial | 2 Blocking, 6 Important, 10 Minor | mixed | Revision 4 | `review3-adversarial.md` |
| Review 3, both | A stage inherited the dispatcher's terminal: the harness could read typed text and write escapes past the log | ruling | K-2, K-8 rows: standard input `/dev/null`; the `terminal` probe | the reviewer's experiment with a pseudo-terminal |
| Review 3, both | `end` during `pack` flagged the ticket; `end` during the harness skipped `pack`, against C06c obligation 1 | ruling | K-8's rows for each stage (design R-24) | Cycle 06c's comment, obligation 1 |
| Review 3, scoped | The `variables` probe failed everywhere | ruling | design Part G: passed and set variables excluded | K-3 |
| Review 3, adversarial | bwrap's `child-pid` under pasta names a process of pasta's own process namespace; stale `info` and marker files; a blocked child after a bwrap failure | ruling | K-7's row on leftovers; design Part D's corrected starting mechanism and U-7, settled at Task 6a's checkpoint | the reviewer's experiments |
| Review 3, adversarial | Special files in `.git` other than the five checked still hang libgit2 | ruling | K-9's walk of `.git` | the reviewer's experiments |
| Review 3, both | The masks' walk refused real toolchains; masks went stale; folder masks contradicted the refusal | ruling | K-11's fixed list, recomputed per sandbox (design R-26) | `~/.cargo` on the planning machine |
| Review 3, both | `factory status` could not show `harness_unavailable`; the Nix trust query blocked `finished()` | ruling | K-12; design R-25 | `src/factory/status.rs:162` |
| Focused check of revision 4 | No new Blocking; 2 Important (`pack`'s home under the work folder; the probe's targets on standard input), 14 Minor | ruling | Revision 5, not independently reviewed | `review4-focused.md` |
| Focused check of revision 4 | R-24 narrows decision 16's "a signal" to one the host did not send | owner confirmation | Asked at approval | design R-24 |
| Task reviews (Tasks 1 to 9), 2026-12-10 | Each task's diff against its brief, the design and the contract | settled | Fix rounds: Task 2 (1 Important), 3 (1 Important), 5 (3 Important and a design defect), 6a (1 Critical, 2 Important), 6b (2 Important), 7 (1 Critical, 1 Important), 9 (1 Important, then one sentence); Tasks 1, 4 and 8 approved without fixes; every fix round re-reviewed | execution ledger, Tasks 1 to 9 |
| Design checkpoints (Tasks 6a and 6b) | Part D's mechanism on this machine | ruling | No change to K-7, K-8 or K-2 to K-4; A-3 (completion by the outermost's group), U-4, U-6 and U-7 settled; SIGTERM to pasta exits 0, so the host never sends it a catchable signal | `the_design_checkpoint` (22 rows); rulings 6a-1 to 6a-4, 6b-1, 6b-2 |
| Final review, security and process, 2026-12-11 | The sandbox, the network rules, the keyring, process handling, the log, the pack's scan | settled | No Critical; 2 Important: the depth bound's arm unpinned (fixed), containers and VMs on host bridges reachable (Known Limit; owner decision); 8 Minor | execution ledger, Task 10 |
| Final review, contract, integration and platforms, 2026-12-11 | Configuration, `factory check`, the CLI, results, documents, test budget, cfg audit, the merge with Cycle 06c | settled | No Critical; 1 Important: `scripts/ticket-loop`'s box lacked `/dev/net/tun`, confirmed by hand (fixed, owner to approve); 7 Minor; cfg audit clean by reading; the merge checklist with Cycle 06c recorded | execution ledger, Task 10 |
| Fix wave and its re-review, 2026-12-11 | 13 items from both halves | settled | 12 addressed, no new Critical or Important; residuals parked (ruling 10-4) | `886b6c47`, `a29ca8ff` |
| Local gate, 2026-12-11 | A14 | settled | See A14; the end-to-end row's bound raised for the fast tier's load | `5484468a` |
