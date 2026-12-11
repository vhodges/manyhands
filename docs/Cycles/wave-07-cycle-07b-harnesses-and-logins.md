---
id: 01M9JY3DV8BSM0BKMG35XHZYMT
title: 'Wave 07 Cycle 07b: Workers At Work: Harnesses, Harness Homes And Logins'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07b: Workers At Work: Harnesses, Harness Homes And Logins

Ticket: vh-d0s9y (`01M9EE16APYM6HHEE4M2N6DSK2`), branch `manyhands/ticket/01M9EE16APYM6HHEE4M2N6DSK2`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 07b design](../plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-design.md). Plan: [Cycle 07b implementation plan](../plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md).

Status: **draft**, revision 1, 2026-12-11. Not yet independently reviewed. Nothing has been run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 9.

## Purpose And Authority

This is the tenth Cycle of Wave 07 and the second of two that put workers to work. Cycle 07 (vh-pwd36, merged at `add81c63`) built the sandbox, the network, the host and a custom harness from `factory.toml`; Cycle 06c (vh-0z35y, merged at `1ea4ff19`) gave the dispatcher its rails, among them the backoff that follows a run a rate limit ended. This Cycle adds what a real harness needs: built-in profiles for Claude Code, Codex and OpenCode; a harness home rebuilt for every run from the sources `factory.toml` names, holding nothing of an earlier run but the login; the login itself, signed in once by `factory login` and given to every run of that harness; the host's report that a rate limit ended a run; `factory check`'s harness and login checks; `factory follow`; and one real harness run on a test ticket. Cycle 08 (vh-pv168) then sets up this project's own factory on it.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 07 amend it: decisions 4 and 15; sections "The factory directory" (`logins/<harness>/`, the sources of harness homes), "The dispatcher" (Before a run step 4), "Workers" (Harnesses, The harness home, and Cycle 07's amendment), "Safety rails, notices and operating commands" (rate limits, logs, `factory check`, the command table) and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-WORKER-001` (the harness's own login is the only credential; skills, plugins and settings copied fresh), `MH-WORKER-002` (built-in harnesses; a custom one says how to recognise its rate-limit refusals), `MH-OPS-002` (a rate-limited run counts toward neither limit), `MH-OPS-003` (follow a run live; the self-check of the harnesses and their logins; each harness signed in once under the factory's own login) and `MH-TRUST-001`.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and their obligations on it: Cycle 07 (document `01M9EHCY4KG9R1P69EP608BCEQ`: its scope line for Cycle 07b, its obligations 1 to 5 and its comment on this ticket of 2026-12-10); Cycle 06c (document `01M9EESP3AJB4BPG6EDZWS4T8D` and its comment on this ticket of 2026-12-10: the host reports `RunEnd::RateLimited` after packing out).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-4).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 07 |
| Ticket branch holds current main | `origin/main` `6a8734a8` merged into the branch as `99e58670` on 2026-12-11 (merged, not rebased; published). Task 0 merges main again |
| Dependencies | vh-pwd36 (Cycle 07) and vh-0z35y (Cycle 06c), closed and merged (`add81c63`, `1ea4ff19`). vh-d0s9y is ready |
| Shared files | Cycle 07's `src/factory/{config,sandbox,stage,host,worker,check}.rs` and their tests; Cycle 06's and 06c's `src/bin/manyhands-cli/{catalog,dispatch,dispatcher}.rs`; the schemas and goldens of the `factory` verbs |
| Parallel work | none on these files: Cycle 08 depends on this Cycle; vh-vcc7m (descriptors before `prepare` and `pack`) and vh-bd835 (a cgroup per sandbox) are open and unscheduled |
| Dependents | Cycle 08 (vh-pv168) |
| Deployments | none: no factory directory on any machine has run a real harness |
| Tools on the planning machine | Claude Code 2.1.291, Codex 0.154.0 and OpenCode 2.2.1, each from the Nix store on `PATH`; an SSH server on port 22; bubblewrap, pasta and `ip` through Devenv |

## Scope

1. **Harness profiles** (K-1, K-2; decisions 7 and 3): the built-in profiles of Claude Code, Codex and OpenCode, and the keys a `[harness.<name>]` table may set.
2. **The harness home** (K-4; RFC decision 15, decision 4): rebuilt in the `prepare` sandbox for every run from `home_sources`, with paths rewritten.
3. **The login in a run** (K-5; decisions 1, 2 and 5): how each kind of login reaches the harness, and never a command line.
4. **Rate limits** (K-6; decision 3, Cycle 06c's obligation).
5. **`factory login`** (K-7; Cycle 07's decision 3).
6. **`factory check`'s harness and login checks** (K-8; decision 6), and the runnable harnesses (K-9).
7. **`factory follow`** (K-10).
8. **The CLI contract** (K-11) and the document amendments (design D-1 to D-5).
9. **One real harness run** (K-12; decision 8).

## Explicit Exclusions And Downstream Obligations

Not this Cycle's: the sandbox, the network, the host's stages and ending, the pack bounds, the run's log and `factory check`'s sandbox probes (Cycle 07); the rails, the backoff and the dispatcher's use of `RunEnd::RateLimited` (Cycle 06c); `factory check`'s definition and key checks, and this project's definitions and skills (Cycle 08, decision 6); a cgroup per sandbox (vh-bd835); closing inherited descriptors (vh-vcc7m).

**Obligations on Cycle 08** (vh-pv168): `factory check` gains the definition and key checks (decision 6), after this Cycle's harness and login checks, in the same `factory_check` data; this project's `factory.toml` names the `home_sources` its workers need; Cycle 08's journeys with real harnesses are the first real runs of Codex and OpenCode.

## Departures From The RFC And The Ticket

1. **Claude's login is a token, not a bind-mounted file** (decision 1). The RFC's "credential file is bind-mounted from `logins/<harness>/`" holds for Codex only (decision 5, through a folder: R-2). Claude's is the token `claude setup-token` prints, kept in `logins/claude/token` and given to each run as `CLAUDE_CODE_OAUTH_TOKEN`; OpenCode's is the file `opencode auth export` writes, imported at the start of each run (decision 2).
2. **The custom harness's keys.** Cycle 07's amendment allows only `command` and `model_args`; this Cycle adds `environment`, `rate_limit_patterns`, `home_sources`, `rewrite` and, for a custom harness, `login` (K-3). A table may take a built-in's name and adjust it (decision 7).
3. **`factory check`'s definition and key checks** move to Cycle 08 (decision 6); the ticket gave them to this Cycle.
4. **The rate-limit patterns are each harness's own** (decision 3), not the script's one regex.

## Required Contract

K-1. **Profiles.** A harness is a profile: its `name`, `command` (one argument holding `{prompt}`, any may hold `{worktree}`), `model_args` (each may hold `{model}`) and the place they go, `environment` (variables set for the harness alone, values free of secrets, `{home}` standing for the run's home), `login` (none, or one of the kinds of K-5), `rate_limit_patterns`, `home_sources`, `rewrite` (files, relative to the home, whose paths are rewritten) and its own folders (relative to the home, where its `home_sources` may lie). `factory.toml`'s harnesses are the three built-ins, each adjusted by a table of its name, then the custom tables in the file's order; a file with no table, and no file at all, has the three built-ins. Everything that reads the harnesses (the runnable set, the host and the pause) sees them all.

K-2. **The built-ins.**

| | `claude` | `codex` | `opencode` |
| --- | --- | --- | --- |
| Command | `claude -p {prompt} --permission-mode bypassPermissions --output-format stream-json --verbose` | `codex exec --dangerously-bypass-approvals-and-sandbox -c check_for_update_on_startup=false -c cli_auth_credentials_store="file" -C {worktree} {prompt}` | `opencode run --standalone --auto {prompt}` |
| Model | `--model {model}` after `claude` | `-m {model}` after `exec` | `-m {model}` after `run` |
| Environment | `DISABLE_AUTOUPDATER=1`, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` | none | none |
| Login | token: `claude setup-token`, then the token pasted, kept as `logins/claude/token`, given as `CLAUDE_CODE_OAUTH_TOKEN` | shared: `codex login --device-auth`, keeping `.codex/auth.json` as `logins/codex/auth.json` | imported: `opencode --standalone auth login`, then `opencode --standalone auth export` kept as `logins/opencode/auth.json`, imported by `opencode --standalone auth import` before each run |
| Own folders | `.claude` | `.codex`, `.agents` | `.config/opencode` |
| Rewritten | `.claude/settings.json`, `.claude/plugins/installed_plugins.json`, `.claude/plugins/known_marketplaces.json` | `.codex/config.toml` | `.config/opencode/opencode.json`, `.config/opencode/opencode.jsonc` |
| Rate limit | `you['’]ve hit your \S+ limit`, `\d+-hour limit reached`, `usage limit reached`, `request rejected \(429\)`, `server is temporarily limiting requests` | `you['’]ve hit your usage limit` | `rate[ _-]?limit`, `too many requests`, `\b429\b`, `you['’]ve hit your` |

Patterns are Rust `regex` syntax matched without regard to case.

K-3. **`[harness.<name>]` tables.** Keys: `command` (required unless the name is a built-in's), `model_args`, `environment` (a table of names to strings), `rate_limit_patterns`, `home_sources`, `rewrite`, and `login` (a custom harness only: `{ command = [...], files = [...] }`, the shared kind). Any other key is `unknown_key`, and so is `login` in a table with a built-in's name. A table with a built-in's name replaces each key it sets and keeps the rest (decision 7); a `command` it sets puts the model after the program, as a custom harness's does. `environment` names match `[A-Z_][A-Z0-9_]*` and are none of K-3 of Cycle 07's passed, set or absent names (`PATH`, `HOME`, `SSH_AUTH_SOCK` and the rest), values hold no control character and no brace but `{home}`; otherwise `invalid_variable`. Each pattern must compile, at most 32 of at most 1 KiB each; otherwise `invalid_pattern`. A `home_sources` entry is an absolute path or one starting `~/`; a `rewrite` or `login.files` entry is a relative path with no `..`; `login.command` follows `command`'s argument rules with no placeholder. Both new codes join the problem codes of `factory_run`, `factory_setup` and `factory_status` (23 in all).

K-4. **The harness home** (RFC decision 15, decision 4). `HOME` stays `workers/<worker>/home`, which `prepare` empties (Cycle 07's K-6). Then, still in the `prepare` sandbox: each allowed `home_sources` entry, mounted read-only for `prepare` alone, is copied to the same path relative to the home (`~/.claude/skills` to `<home>/.claude/skills`), folders, regular files and links as they are and nothing else, at most 1 GiB and 200,000 entries in all (more fails `prepare`); in each copied file `rewrite` names, of at most 8 MiB, every occurrence of the operator's home followed by `/` becomes the run's home followed by `/`; and, for a shared login, each of the login's files becomes a link to `/run/manyhands/login/<its name>`. A source that does not exist is passed over. Nothing outside the sandbox writes the home. A `home_sources` entry is refused, which makes its harness not runnable (K-9), when it lies outside the home, is or holds the home, is, holds or lies in the factory directory, the data directory, or a credential path of Cycle 07's list other than the harness's own folders, or is or holds one of the harness's login files.

K-5. **The login in a run** (decisions 1, 2, 5). The login is never on a command line and never in the dispatcher's environment of a stage.

| Kind | Kept | In the harness's sandbox | Given to the harness |
| --- | --- | --- | --- |
| token (`claude`) | `logins/<harness>/token`, one line | the file read-only at `/run/manyhands/login/token` | the `harness` stage reads it and sets `CLAUDE_CODE_OAUTH_TOKEN` for the harness alone |
| shared (`codex`, a custom harness) | `logins/<harness>/<file name>` for each `files` entry | the folder `logins/<harness>` read-write at `/run/manyhands/login` (R-2) | each `files` path in the home is a link there (K-4); Codex's `.codex/auth.lock` is linked too |
| imported (`opencode`) | `logins/<harness>/auth.json` | the file read-only at `/run/manyhands/login/auth.json` | the `harness` stage runs the import, within 60 seconds and with its output in the log, before the harness |

Every harness runs through the internal `harness` stage, which then executes the harness's command in its own process, so Cycle 07's completion and ending rules hold unchanged. A login that cannot be read, or an import that fails, ends the harness stage with a non-zero status before the harness starts.

K-6. **Rate limits** (decision 3). The host keeps the last 40 lines, each cut to 4 KiB, of the harness stage's output as the log has it. When the harness's status is not 0 (a signal included, whoever sent it) and one of the harness's patterns matches one of those lines, the pack stage runs as for any run, and when it packs, the run ends `RunEnd::RateLimited` instead of `Exited`; any other pack result ends the run as it does today. The output of `prepare` and `pack` is never matched.

K-7. **`factory login --harness <name>`** (Cycle 07's decision 3). Linux only (`platform_unsupported` elsewhere), refuses `--repo`, and needs a terminal: without one, or with `--non-interactive`, it answers `usage_error`, as it does for a harness with no login or one `factory.toml` does not define. It needs the sandbox's tools (`sandbox_unavailable`). It makes the factory directory and `logins/<harness>/` when they are missing, private and not links (`invalid_path` otherwise). It runs the harness's login in a login sandbox: the harness's isolation and network, an empty temporary home, no worker folders, `TERM` passed, and the operator's terminal as its standard input, output and error. When the login command exits 0 the login is kept, private, by an atomic replacement: a token, read from the operator with echo off and one line of printable characters at most 4 KiB; a shared login's files, read from the login's home without following links, each at most 1 MiB; an imported login, the export's output, written by the login stage into the login's home. The temporary home is then removed. The answer is `ok` with `factory_login` data; a login command that does not exit 0, or a token prompt the operator cancels, answers `cancelled` and keeps nothing. Runs in progress keep the login they started with.

K-8. **`factory check`'s harness and login checks** (decision 6). After the 18 sandbox checks, for each harness in K-1's order: `harness:<name>`, `ok` when its program is found (Cycle 07's rule), its `home_sources` are allowed and `<program> --version` exits 0 in a scratch worker's harness sandbox within 10 seconds, `missing` when the program is not found, `skipped` when a sandbox check did not pass, and `failed` otherwise; and, for a harness with a login, `login:<name>`, `ok` when the login is kept and, for a token, younger than 365 days (its reason gives its age in days), `missing` when it is not kept, and `failed` when it is over a year old or, for an imported login, when the import fails in a scratch sandbox. `ready` is true when every sandbox check passes and at least one harness has its checks `ok`. `factory run`'s start check is still the sandbox checks alone.

K-9. **The runnable harnesses.** A harness is runnable when its program is found as Cycle 07 says, its `home_sources` are allowed, and its login, when it has one, is kept. An agent whose harness is not runnable is paused `harness_unavailable`, in `factory run`, `--dry-run` and `factory status` alike.

K-10. **`factory follow [--worker <name>]`.** Refuses `--repo`, needs the factory's store, and runs on every platform. It follows the worker's run in progress or, failing that, its latest run; without `--worker`, the run in progress that started last or, failing that, the latest run. It prints the run's log from the start and then what is added, once a second, until the run has ended and its log is read to the end; an interrupt ends it with `ok`. Claude's stream-json lines are shown as readable lines, each a turn's text, a tool's name or the result; every other line is shown as it is. With `--json`, each new part is one `factory_follow` envelope carrying the text as the log has it. A worker `factory.toml` does not name answers `usage_error`; no run at all answers `ok` with no run.

K-11. **The CLI contract.** Two verbs join (103 in all): `factory login` (option `--harness <name>`, required) and `factory follow` (option `--worker <name>`), with their schemas and goldens. `factory_check`'s check names gain `harness:<name>` and `login:<name>`. The internal stages gain `harness` and `login`. No result code is new.

K-12. **The real run** (decision 8). On the planning machine: a bare scratch repository reached over `ssh://localhost`, a factory directory and a data directory of their own, an agent on the built-in `claude` harness whose definition is approved, and a test ticket in its queue; the owner runs `factory login --harness claude`; `factory run --once` runs it. The ticket records the `factory check` output, the run's end, its published commit and an excerpt of its log.

## Acceptance And Exit Evidence

Planned; nothing has been run.

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1 to K-3 | `factory::config_tests::{harnesses_and_sandbox_paths, harness_commands_expand}` (E-1, E-2), `factory::harness_tests::the_built_in_profiles` | |
| A2 | K-4 | `factory::stage_tests::the_home_is_rebuilt` (real): a second run's home holds only its sources and its login's links | |
| A3 | K-5 | `factory::host_tests::the_login_reaches_the_harness` (real); `factory::sandbox_tests::the_arguments` (E-3): no login on any command line | |
| A4 | K-6 | `factory::host_tests::a_rate_limit_ends_the_run` (real), test first | |
| A5 | K-7 | `factory::login_tests::the_login_is_kept` (real); the `factory login` rows in `tests/cli/factory.rs` and the binary's unit tests, with its golden | |
| A6 | K-8 | `factory::check_tests::the_harness_checks`; the `factory check` rows (E-5), with its golden | |
| A7 | K-9 | `factory::config_tests::runnable_harnesses_need_a_mounted_program` (E-2); the binary's `status_and_a_dry_run_show_harness_unavailable…` (E-4) | |
| A8 | K-10 | `factory::follow_tests::{which_run, following}`; the `factory follow` rows, with its golden | |
| A9 | K-11 | the inventory, help, schema and contract tests (E-7, E-8) | |
| A10 | K-12 | the real run, recorded in the ticket | |
| A11 | Scope 8 | The amendments D-1 to D-5 | |
| A12 | AGENTS.md gates | Static gates; the fast tier under Devenv; `cli_remote` once (the CLI's `factory` verbs) | |

## Product-Owner Decisions

Decisions 1 to 8 of 2026-12-11, answering the planning questions; decision 9 of 2026-12-11, the design outline:

1. **Claude's login is a long-lived token.** `factory login --harness claude` runs `claude setup-token` in the sandbox; the operator signs in on another device, pastes the code, then pastes the printed token, which the factory keeps in `logins/claude/` and gives each run as `CLAUDE_CODE_OAUTH_TOKEN`. It never refreshes, so any number of workers share it; it lasts a year. This amends the RFC's bind-mounted file for Claude.
2. **OpenCode's login is exported and imported.** OpenCode 2 keeps logins in its session database: the operator signs in with `opencode auth login` in the sandbox, the factory keeps `opencode auth export`'s file and imports it at the start of every run. OAuth refreshes made during a run are lost.
3. **A rate limit is recognised by the harness's own words on a failed exit.** Each built-in's patterns match only its harness's limit messages, on the last 40 lines of the harness's own output, and only when the harness exits non-zero; a custom harness sets `rate_limit_patterns`, under the same rule.
4. **The harness home's sources are named in `factory.toml`.** Per harness, `home_sources` lists files and folders under the operator's harness folder, copied by the `prepare` stage inside the sandbox to the same place in the run's home, with the operator's path rewritten in the files the profile names. Nothing is copied when the key is absent.
5. **Codex's login is signed in by device code and shared.** `factory login --harness codex` runs `codex login --device-auth` in the sandbox; the resulting `auth.json` is shared read-write by every Codex worker, so a refresh by one reaches the others. Two workers renewing at once can meet `refresh_token_reused`, a Known Limit; the cure is to log in again.
6. **`factory check` adds the harness and login checks.** The definition and key checks need `factory setup` and the clones, and move to Cycle 08.
7. **A table may adjust a built-in.** A `[harness.<name>]` table with a built-in's name replaces each key it sets and keeps the rest, so a harness's changed flags or messages are fixed in `factory.toml` without a release.
8. **The real run is Claude Code on a local repository over SSH.** A bare scratch repository on the planning machine reached over `ssh://localhost`; the owner runs `factory login --harness claude` at their terminal and approves adding the factory's key to `~/.ssh/authorized_keys`; the implementer does the rest and records the result in the ticket.
9. **The design outline approved** ("Looks good, go ahead"), with Claude's, Codex's and OpenCode's commands as K-2 gives them, the in-sandbox filling of the home, the login never on a command line, the harness and login checks outside `factory run`'s start check, `factory follow`'s rules and the Known Limits below.

## Known Limits

- **Codex's renewal race**: two Codex workers renewing the login at once can meet `refresh_token_reused`; the other Codex workers then fail until the operator runs `factory login --harness codex` again (decision 5).
- **Codex's login folder is shared**: Codex writes its login by a temporary file and a rename in the login's own folder, so the whole of `logins/codex/` is writable by Codex workers (R-2), and a file one leaves there is seen by later Codex runs, as the shared `auth.json` itself can carry data from run to run.
- **OpenCode's refreshes are lost**: a provider login that rotates its token during a run is lost at the run's end; the operator signs in again when imports start failing (decision 2).
- **Claude's token lasts a year**: `factory check` reports its age and fails it after 365 days.
- **A rate limit is recognised by text**: an agent that makes its harness fail while printing a limit message has its run counted as rate-limited, so it counts toward neither limit (decision 3); a harness whose limit message changes is fixed by `rate_limit_patterns` in `factory.toml` (decision 7).
- **A login that fails inside a run counts as a run**: an import that fails, or a login removed between the dispatcher's choice and the run's start, ends the harness with a non-zero status before it starts, which the dispatcher counts as a run without progress (R-12); `factory check`'s login check catches a broken import first.
- **The sources reach workers as they are**: a setting the operator names in `home_sources`, a secret included, is in every run's home.
- **The home is copied for every run**, up to 1 GiB.
- **`factory follow` renders Claude's output only**; Codex's and OpenCode's are shown as they are.
- **No definition or key check yet** (decision 6).
- **Codex and OpenCode have not run for real**: their profiles are pinned by library tests; Cycle 08's journeys are their first real runs.

## Open Questions

None.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | Claude's and Codex's refresh tokens rotate, so a credential file shared by isolated workers can be invalidated | decision | Decisions 1 and 5 | Claude Code's authentication and troubleshooting docs; Codex's CI auth guide and `login/src/auth/manager.rs` |
| Planning research | OpenCode 2 keeps logins in its session database; its `run` lost `--dir` and needs `--standalone` | decision | Decision 2; K-2 | OpenCode's v2 docs; `opencode run --help` 2.2.1 |
| Planning research | The script's one regex counts test output that mentions 429 as a rate limit, which escapes the rails | decision | Decision 3 | `scripts/ticket-loop:568-569` |
| Planning research | Any check added to `check()` gates `factory run` | ruling | K-8: the harness and login checks are outside the start check | `src/bin/manyhands-cli/dispatcher.rs` (`sandbox_settings`, `first_problem`) |
| Planning research | The sandbox's environment is on bubblewrap's command line, which `ps` shows | ruling | K-5: the login is set inside the sandbox by the `harness` stage | `src/factory/sandbox.rs` (`--setenv`) |
| Planning research | Codex replaces `auth.json` by a temporary file and a rename next to the link's target, so one bind-mounted file cannot take a renewal | ruling | R-2: the folder `logins/codex` mounted, with links from the home | `codex-rs/login/src/auth/storage.rs` and `storage_file.rs` |
| Planning research | Who owns the definition and key checks | decision | Decision 6 | the Wave's 07b list; RFC "`factory check`" |
| Planning research | A custom harness of a built-in's name | decision | Decision 7 | Cycle 07's obligation 2 |
| Planning research | Where the real run is | decision | Decision 8 | the ticket's acceptance |
