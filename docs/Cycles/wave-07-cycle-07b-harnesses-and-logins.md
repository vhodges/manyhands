---
id: 01M9JY3DV8BSM0BKMG35XHZYMT
title: 'Wave 07 Cycle 07b: Workers At Work: Harnesses, Harness Homes And Logins'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07b: Workers At Work: Harnesses, Harness Homes And Logins

Ticket: vh-d0s9y (`01M9EE16APYM6HHEE4M2N6DSK2`), branch `manyhands/ticket/01M9EE16APYM6HHEE4M2N6DSK2`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 07b design](../plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-design.md). Plan: [Cycle 07b implementation plan](../plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md).

Status: **draft**, revision 2, 2026-12-11. Revision 1 had three independent reviews; revision 2 has not been independently reviewed. Nothing has been run.

Revision history:

- Revision 1 (Cycle document `38817ad7`, design `89ee4cf6`, plan `64ca17b6`): first draft, after the owner's decisions 1 to 9.
- Revision 2: three independent reviews of revision 1 (source and feasibility: 2 Blocking, 8 Important, 13 Minor; contract, consistency and completeness: 2 Blocking, 17 Important, 19 Minor, 8 owner questions; adversarial: 3 Blocking, 9 Important, 16 Minor), each finding checked before it was applied, and the owner's decisions 10 to 15. A rate limit is read from the harness's own error event, never for a run the host ended (K-6); the run's login is redacted from its log (K-5); Claude's token reaches the harness through a pipe `launch` gives bubblewrap, with no stage of ours inside the sandbox; OpenCode's import runs in `prepare`, and a missing login stops a run before it starts, so neither counts (K-5); `factory login` uses the terminal device, restores it, holds a lock per harness and repairs Codex's folder (K-7); `factory follow` filters what it decodes and ends when no dispatcher is left (K-10); the home's sources are bound only when they exist and, for a built-in, may lie only in the harness's own folders (K-4).

## Purpose And Authority

This is the tenth Cycle of Wave 07 and the second of two that put workers to work. Cycle 07 (vh-pwd36, merged at `add81c63`) built the sandbox, the network, the host and a custom harness from `factory.toml`; Cycle 06c (vh-0z35y, merged at `1ea4ff19`) gave the dispatcher its rails, among them the backoff that follows a run a rate limit ended. This Cycle adds what a real harness needs: built-in profiles for Claude Code, Codex and OpenCode; a harness home rebuilt for every run from the sources `factory.toml` names, holding nothing of an earlier run but the login; the login itself, signed in once by `factory login` and given to every run of that harness; the host's report that a rate limit ended a run; `factory check`'s harness and login checks; `factory follow`; and one real harness run on a test ticket. Cycle 08 (vh-pv168) then sets up this project's own factory on it.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 07 amend it: its Goals, decisions 4 and 15; sections "The factory directory" (`logins/<harness>/`, the sources of harness homes), "The dispatcher" (Before a run step 4), "Workers" (Harnesses, The harness home, and Cycle 07's amendment), "Safety rails, notices and operating commands" (rate limits, logs, `factory check`, the command table) and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-WORKER-001` (the harness's own login is the only credential; skills, plugins and settings copied fresh), `MH-WORKER-002` (built-in harnesses; a custom one says how to recognise its rate-limit refusals), `MH-OPS-002` (a rate-limited run counts toward neither limit), `MH-OPS-003` (follow a run live; the self-check of the harnesses and their logins; each harness signed in once under the factory's own login) and `MH-TRUST-001` (no credential in logs).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and their obligations on it: Cycle 07 (document `01M9EHCY4KG9R1P69EP608BCEQ`: its scope line for Cycle 07b, its obligations 1 to 5 and its comment on this ticket of 2026-12-10, with its decision 3); Cycle 06c (document `01M9EESP3AJB4BPG6EDZWS4T8D` and its comment on this ticket of 2026-12-10: the host reports `RunEnd::RateLimited` after packing out; its decision 15, that a failure to start is never counted).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-4).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 07 |
| Ticket branch holds current main | `origin/main` `6a8734a8` merged into the branch as `99e58670` on 2026-12-11 (merged, not rebased; published). Task 0 merges main again |
| Dependencies | vh-pwd36 (Cycle 07) and vh-0z35y (Cycle 06c), closed and merged (`add81c63`, `1ea4ff19`). vh-d0s9y is ready |
| Shared files | Cycle 07's `src/factory/{config,sandbox,stage,process,host,worker,check,setup}.rs` and their tests; Cycle 06b's `run.rs` and `run/after.rs`; Cycle 06's and 06c's `src/bin/manyhands-cli/{catalog,dispatch,dispatcher,startup}.rs`; the schemas and goldens of the `factory` verbs; `docs/RFC/cli-contract.md`'s taxonomy, which `tests/cli/inventory.rs` reads |
| Parallel work | none on these files: Cycle 08 depends on this Cycle; vh-vcc7m (descriptors before `prepare` and `pack`) and vh-bd835 (a cgroup per sandbox) are open and unscheduled |
| Dependents | Cycle 08 (vh-pv168) |
| Deployments | none: no factory directory on any machine has run a real harness |
| Tools on the planning machine | Claude Code 2.1.291, Codex 0.154.0 and OpenCode 2.2.1, each from the Nix store on `PATH`; an SSH server on port 22; bubblewrap, pasta and `ip` through Devenv |

## Scope

1. **Harness profiles** (K-1 to K-3; decisions 7 and 10): the built-in profiles of Claude Code, Codex and OpenCode, and the keys a `[harness.<name>]` table may set.
2. **The harness home** (K-4; RFC decision 15, decision 4): rebuilt in the `prepare` sandbox for every run from `home_sources`, with paths rewritten.
3. **The login in a run** (K-5; decisions 1, 2, 5, 11, 12): how each kind of login reaches the harness, never on a command line, and redacted from the log.
4. **Rate limits** (K-6; decisions 3, 10 and 15, Cycle 06c's obligation).
5. **`factory login`** (K-7; Cycle 07's decision 3, decisions 11 and 13).
6. **`factory check`'s harness and login checks** (K-8; decision 6), and the runnable harnesses (K-9).
7. **`factory follow`** (K-10).
8. **The CLI contract** (K-11) and the document amendments (design D-1 to D-5).
9. **One real harness run** (K-12; decision 8).

## Explicit Exclusions And Downstream Obligations

Not this Cycle's: the sandbox, the network, the host's stages and ending, the pack bounds, the run's log and `factory check`'s sandbox probes (Cycle 07); the rails, the backoff and the dispatcher's use of `RunEnd::RateLimited` (Cycle 06c); `factory check`'s definition and key checks, and this project's definitions and skills (Cycle 08, decision 6); a cgroup per sandbox (vh-bd835); closing inherited descriptors (vh-vcc7m); judging the runnable harnesses again while a dispatcher runs (a Known Limit).

**Obligations on Cycle 08** (vh-pv168): `factory check` gains the definition and key checks (decision 6), after this Cycle's harness and login checks, in the same `factory_check` data; this project's `factory.toml` names the `home_sources` its workers need; Cycle 08's journeys with real harnesses are the first real runs, and the first finished sign-ins, of Codex and OpenCode; they record whether Claude Code exits non-zero when a usage limit ends a run (U-2), and whether the events and patterns K-2 gives match what each harness prints.

## Departures From The RFC And The Ticket

1. **Claude's login is a token, not a bind-mounted file** (decision 1). The RFC's "credential file is bind-mounted from `logins/<harness>/`" holds for Codex only, through a folder (decision 5, R-2). Claude's is the token `claude setup-token` prints, kept in `logins/claude/token` and given to the harness through bubblewrap's argument pipe; OpenCode's is the file `opencode auth export` writes, imported in `prepare` (decision 2).
2. **The custom harness's keys.** Cycle 07's amendment allows only `command` and `model_args`; this Cycle adds `environment`, `rate_limit_patterns`, `home_sources`, `rewrite` and, for a custom harness, `login` (K-3). A table may take a built-in's name and adjust it (decision 7).
3. **`factory check`'s definition and key checks** move to Cycle 08 (decision 6); the ticket gave them to this Cycle.
4. **The rate-limit patterns are each harness's own, matched in its own error event** (decisions 3 and 10), not the script's one regex over the last lines.
5. **Codex's login folder is writable by Codex workers, and the factory acts on it** (decisions 5 and 11). The RFC's goal that the dispatcher never acts outside the sandbox on anything a worker can write does not hold for `logins/codex`: `factory login --harness codex` repairs that folder from outside, by name and without following links (K-7), and the host reads `auth.json`'s values there to redact them (K-5).
6. **A harness's output is logged with its login redacted** (decision 12), where the RFC says a harness's own output is logged as it is: `MH-TRUST-001` says no credential appears in the factory's logs.

## Required Contract

K-1. **Profiles.** A harness is a profile: its `name`, `command` (one argument holding `{prompt}`, any may hold `{worktree}`), `model_args` (each may hold `{model}`) and the place they go, `environment` (variables set for the harness alone, values free of secrets, `{home}` standing for the run's home), `login` (none, or one of the kinds of K-5), `rate_limit_patterns` and where they are matched (K-6), `home_sources`, `rewrite` (files, relative to the home, whose paths are rewritten), its own folders (relative to the home, where a built-in's `home_sources` must lie) and its cleared caches (folders of the worker's `cache` that `prepare` removes). `factory.toml`'s harnesses are the three built-ins, each adjusted by a table of its name, then the custom tables in the file's order; a file with no table, and no file at all, has the three built-ins. Everything that reads the harnesses (the runnable set, the host and the pause) sees them all.

K-2. **The built-ins.**

| | `claude` | `codex` | `opencode` |
| --- | --- | --- | --- |
| Command | `claude -p {prompt} --permission-mode bypassPermissions --output-format stream-json --verbose` | `codex exec --json --dangerously-bypass-approvals-and-sandbox -c check_for_update_on_startup=false -c cli_auth_credentials_store="file" -C {worktree} {prompt}` | `opencode run --standalone --auto --format json {prompt}` |
| Model | `--model {model}` after `claude` | `-m {model}` after `exec` | `-m {model}` after `run` |
| Environment | `DISABLE_AUTOUPDATER=1`, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` | none | none |
| Login | token: `claude setup-token`, then the token pasted; kept as `logins/claude/token`; given as `CLAUDE_CODE_OAUTH_TOKEN` | shared: `codex login --device-auth -c cli_auth_credentials_store="file"`, keeping `.codex/auth.json` as `logins/codex/auth.json`; `.codex/auth.json` and `.codex/auth.lock` linked | imported: `opencode --standalone auth login`, then `opencode --standalone auth export` kept as `logins/opencode/auth.json`; imported by `opencode --standalone auth import <file>` in `prepare` |
| Own folders | `.claude` | `.codex`, `.agents` | `.config/opencode` |
| Cleared caches | none | none | `cache/xdg/opencode` |
| Rewritten | `.claude/settings.json`, `.claude/plugins/installed_plugins.json`, `.claude/plugins/known_marketplaces.json` | `.codex/config.toml` | `.config/opencode/opencode.json`, `.config/opencode/opencode.jsonc` |
| Error event | a standard-output line that is a JSON object with `type` `result` and `is_error` `true`; its `result` | a standard-output line that is a JSON object with `type` `error` (its `message`) or `turn.failed` (its `error.message`) | a standard-output line that is a JSON object with `type` `error`; its `error.message` |
| Rate limit | `you['’]ve hit your \S+ limit`, `\d+-hour limit reached`, `usage limit reached`, `request rejected \(429\)`, `server is temporarily limiting requests` | `you['’]ve hit your usage limit` | `rate[ _-]?limit`, `too many requests`, `\b429\b`, `you['’]ve hit your` |

Patterns are Rust `regex` syntax (decision 14) matched without regard to case.

K-3. **`[harness.<name>]` tables.** Keys: `command` (required unless the name is a built-in's), `model_args`, `environment` (a table of names to strings), `rate_limit_patterns`, `home_sources`, `rewrite`, and `login` (a custom harness only: `{ command = [...], files = [...] }`, the shared kind). Any other key is `unknown_key`, and so is `login` in a table with a built-in's name (R-3). A table with a built-in's name replaces each other key it sets and keeps the rest (decision 7); a `command` it sets puts the model after the program, as a custom harness's does; a custom harness's patterns are matched on its raw output (K-6). `environment` names match `[A-Z_][A-Z0-9_]*` and are none of Cycle 07's passed, set or absent names, `TERM`, the login's variable, nor a name ending `_TOKEN`, `_KEY`, `_SECRET` or `_PASSWORD`; values hold no control character and no brace but `{home}`; otherwise `invalid_variable`. Each pattern must compile, at most 32 of at most 1 KiB each; otherwise `invalid_pattern`. A `home_sources` entry is an absolute path or one starting `~/`; a `rewrite` or `login.files` entry is a relative path with no `..`, and `login.files` names no file name twice; `login.command` follows `command`'s argument rules with no placeholder. Both new codes join the problem codes of `factory_run`, `factory_setup` and `factory_status` (23 in all).

K-4. **The harness home** (RFC decision 15, decision 4). `HOME` stays `workers/<worker>/home`, which `prepare` empties (Cycle 07's K-6), and `prepare` also removes the profile's cleared caches. Then, still in the `prepare` sandbox: each allowed `home_sources` entry that exists when the run starts, mounted read-only for `prepare` alone, is copied to the same path relative to the home (`~/.claude/skills` to `<home>/.claude/skills`), folders, regular files and links as they are and nothing else, at most 1 GiB and 200,000 entries in all (more fails `prepare`); in each copied regular file `rewrite` names, of at most 8 MiB, every occurrence of the operator's home followed by `/` becomes the run's home followed by `/`; and, for a shared login, each of the login's link paths becomes a link to `/run/manyhands/login/<its file name>`. Nothing outside the sandbox writes the home. A `home_sources` entry is refused, which makes its harness not runnable (K-9), when, as written: it lies outside the home; for a built-in it lies outside the harness's own folders, and for a custom harness it is, holds or lies in a credential path of Cycle 07's list; it is or holds the home, the factory directory or the data directory; it is, holds or lies in one of the harness's login paths (judged by path, whether or not the file exists); or it overlaps another entry or a login link; or when, resolved, it is or lies in `/proc`, `/sys`, `/dev`, `/run`, `/tmp`, the Nix daemon's folder, the factory directory, the data directory or a credential path other than the harness's own folders. A resolved path may lie outside the home, as a Nix store file does.

K-5. **The login in a run** (decisions 1, 2, 5, 11, 12). The login is never on a command line, in a `--setenv`, or in the dispatcher's environment of a stage. Before it starts a run, the host looks at the harness's kept login without following links; a login that is not a regular, non-empty file ends the run `failed:harness_failed` with nothing started, which is never counted (Cycle 06c's decision 15).

| Kind | Kept | How the run gets it |
| --- | --- | --- |
| token (`claude`) | `logins/<harness>/token`, one line | `launch` reads the file outside the sandbox and gives bubblewrap `--setenv <variable> <token>` through a pipe (`--args`), so it is in the harness's environment only; nothing is mounted |
| shared (`codex`, a custom harness) | `logins/<harness>/<file name>` for each `files` entry | the folder `logins/<harness>` read-write at `/run/manyhands/login` in the harness's sandbox (R-2); each link path in the home is a link there (K-4) |
| imported (`opencode`) | `logins/<harness>/auth.json` | the file read-only at `/run/manyhands/login/auth.json` in the `prepare` sandbox only, where `prepare` runs the import within 60 seconds after filling the home; a failed import fails `prepare` (`failed:prepare_failed`, never counted) |

**Redaction** (decision 12). When the run starts the host reads its login, without following links and at most 1 MiB: the token; the string values of at least 16 characters of the OpenCode export and of Codex's `auth.json`. Every exact occurrence of each in the run's output is replaced by `[login]` before the output reaches the log or K-6's tails.

K-6. **Rate limits** (decisions 3, 10, 15). The host keeps the last 40 lines, each cut to 4 KiB, of each of the harness stage's two streams, as they come from the filter and the redaction and whatever the log's cut. A run is rate-limited when the harness exits with a status other than 0 on its own (not ended by the host) and, for a built-in, a standard-output line among those 40 is the harness's error event (K-2) whose message one of its patterns matches; for a custom harness, when a pattern matches any of those lines. Then the pack stage runs as for any run, and when it packs, the run ends `RunEnd::RateLimited` instead of `Exited`; a pack that fails, finds the run not its own, or ends by the worker's fault with an empty pack, ends the run as it does today. The output of `prepare` and `pack` is never matched.

K-7. **`factory login --harness <name>`** (Cycle 07's decision 3, decisions 11 and 13). Linux only (`platform_unsupported` elsewhere); refuses `--repo`; a command that may prompt, so it opens the terminal device, under `--json` too. A harness with no login, or one `factory.toml` does not define, is `usage_error`; a `factory.toml` the reader refuses is `invalid_configuration`; the sandbox's tools missing is `sandbox_unavailable` with `factory_login` data; no terminal, or `--non-interactive`, is `usage_error`; another `factory login` of the same harness in progress is `busy`. It makes the factory directory and `logins/<harness>/` when they are missing, private and not links (`invalid_path` when one is a link or not a folder, or the factory directory is open to others). It runs the harness's login in a login sandbox: the harness's isolation and network, an empty temporary home, no worker folders, `TERM` passed, and the terminal device as its standard input, output and error. The terminal's mode is saved first and restored on every path, an interrupt included. When the login command exits 0 the login is kept, private, by a new file renamed over the kept name: a token, read from the operator with echo off, one line of 20 to 4,096 printable ASCII characters with no space; a shared login's files, read from the login's home without following links, each at most 1 MiB; an imported login, the export's output, which the login stage writes into the login's home. For a shared login `factory login` first repairs `logins/<harness>`: the folder made private, anything but a regular file at a kept name or at the lock's name removed as it is, an empty lock file made, and the lock held (at most 10 seconds) while the files are renamed. The temporary home is removed at the end, and an earlier one left by a killed login at the start. The answer is `ok` with `factory_login` data; a login command that exits non-zero is `unlock_failed`; an operator who cancels (an interrupt, the end of input, an empty token) gets `cancelled`; nothing is kept on either. A token or imported login takes effect at the next run; a running Codex worker reads the new shared login at its next read.

K-8. **`factory check`'s harness and login checks** (decision 6). After the 18 sandbox checks, for each harness in K-1's order, `harness:<name>` and then, for a harness with a login, `login:<name>`. `harness:<name>` is `missing` when the program is not found (Cycle 07's rule), `skipped` when a sandbox check did not pass, `failed` when a `home_sources` entry is refused or `<program> --version` does not exit 0 within 10 seconds in a scratch worker's harness sandbox, and `ok` otherwise. `login:<name>` is `missing` when the login is not kept, `failed` when it is not a regular file, when a token is over 365 days old, or when Codex's folder holds anything but regular files at its kept and lock names, and `ok` otherwise, its reason giving the login's age in days. `ready` is true when every sandbox check passes and at least one harness's checks are all `ok`. `factory run`'s start check is still the sandbox checks alone. Reasons name no path and quote no tool's output.

K-9. **The runnable harnesses.** A harness is runnable when its program is found as Cycle 07 says, its `home_sources` are allowed, and its login, when it has one, is kept as a regular, non-empty file. An agent whose harness is not runnable is paused `harness_unavailable`, in `factory run`, `--dry-run` and `factory status` alike; `factory run` judges this when it starts, as Cycle 07 does.

K-10. **`factory follow [--worker <name>]`.** Refuses `--repo` and runs on every platform. It follows a run of kind `run`: the worker's run in progress or, failing that, its latest; without `--worker`, the run in progress that started last or, failing that, the latest. It prints the run's log from the start and then what is added, once a second, until the run has ended and its log is read to the end, or until no dispatcher is running and the log has not grown for 10 seconds (the answer then says the run had not ended); an interrupt ends it with `ok`. A log that does not exist yet is waited for; a log that is not a regular file is not read. Claude's stream-json lines are shown as readable lines, each a turn's text, a tool's name or the result, every decoded string passed through a filter that removes control characters, escape characters, the C1 range and the bidirectional and format characters, each further line of a string indented; every other line is shown as it is. With `--json`, each new part is one `factory_follow` envelope carrying the text as the log has it, decoded as UTF-8 with invalid bytes replaced. A worker `factory.toml` does not name is `usage_error`; no store or no run answers `ok` with no run.

K-11. **The CLI contract.** Two verbs join (103 in all): `factory login` (option `--harness <name>`, required; it may prompt) and `factory follow` (option `--worker <name>`), each with its taxonomy row, schema and golden. `factory_check`'s check names gain `harness:<name>` and `login:<name>`, and `ready` its new meaning. The internal stages gain `login`. No result code is new; `sandbox_unavailable` may carry `factory_login` data.

K-12. **The real run** (decision 8). On the planning machine: a bare scratch repository reached over `ssh://localhost`, its key's line in `~/.ssh/authorized_keys` restricted to Git (`restrict` and `git-shell`), a factory directory and a data directory of their own, an agent on the built-in `claude` harness whose definition is approved, and a test ticket in its queue; the owner runs `factory login --harness claude`; `factory run --once` runs it. The ticket records the `factory check` output, the run's end, its published commit and an excerpt of its log, which holds no login.

## Acceptance And Exit Evidence

Planned; nothing has been run.

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1 to K-3 | `factory::config_tests::{harnesses_and_sandbox_paths, harness_commands_expand, the_settings_parse}` (E-1, E-2, E-10), `factory::harness_tests::the_built_in_profiles` | |
| A2 | K-4 | `factory::config_tests::home_sources_are_refused`; `factory::worker_tests::the_home_is_filled` (bounds, links, rewrite); `factory::host_tests::the_home_is_rebuilt` (real) | |
| A3 | K-5 | `factory::host_tests::the_login_reaches_the_harness` (real): the token in the harness's environment, in no process's command line and redacted from the log; the shared link renewed by rename; the import in `prepare`; a missing login stops the run before it starts; `factory::sandbox_tests::the_arguments` (E-3) | |
| A4 | K-6 | `factory::host_tests::a_rate_limit_ends_the_run` (real), test first; `factory::harness_tests::the_built_in_profiles` (events and patterns) | |
| A5 | K-7 | `factory::login_tests::the_login_is_kept` (real); the binary's `factory login` unit rows; the `factory login` rows in `tests/cli/factory.rs`, with its golden; the owner's U-1 record | |
| A6 | K-8 | `factory::check_tests::the_harness_checks`; the `factory check` rows (E-5, E-11), with its golden | |
| A7 | K-9 | `factory::config_tests::runnable_harnesses_need_a_mounted_program` (E-2); the binary's `status_and_a_dry_run_show_harness_unavailable…` (E-4) | |
| A8 | K-10 | `factory::follow_tests::{which_run, following, rendering}`; the `factory follow` rows, with its golden | |
| A9 | K-11 | the inventory, taxonomy, help, schema and contract tests (E-7, E-8) | |
| A10 | K-12 | the real run, recorded in the ticket | |
| A11 | Scope 8 | The amendments D-1 to D-5 | |
| A12 | AGENTS.md gates | Static gates; the fast tier under Devenv; `cli_remote` once (the CLI's `factory` verbs) | |

## Product-Owner Decisions

Decisions 1 to 8 of 2026-12-11, answering the planning questions; decision 9 of 2026-12-11, the design outline; decisions 10 to 15 of 2026-12-11, answering the first reviews:

1. **Claude's login is a long-lived token.** `factory login --harness claude` runs `claude setup-token` in the sandbox; the operator signs in on another device, pastes the code, then pastes the printed token, which the factory keeps in `logins/claude/` and gives each run as `CLAUDE_CODE_OAUTH_TOKEN`. It never refreshes, so any number of workers share it; it lasts a year. This amends the RFC's bind-mounted file for Claude.
2. **OpenCode's login is exported and imported.** OpenCode 2 keeps logins in its session database: the operator signs in with `opencode auth login` in the sandbox, the factory keeps `opencode auth export`'s file and imports it at the start of every run. OAuth refreshes made during a run are lost.
3. **A rate limit is recognised by the harness's own words on a failed exit.** Each built-in's patterns match only its harness's limit messages, and only when the harness exits non-zero; a custom harness sets `rate_limit_patterns`, under the same rule. Decision 10 says where they are matched.
4. **The harness home's sources are named in `factory.toml`.** Per harness, `home_sources` lists files and folders under the operator's harness folder, copied by the `prepare` stage inside the sandbox to the same place in the run's home, with the operator's path rewritten in the files the profile names. Nothing is copied when the key is absent.
5. **Codex's login is signed in by device code and shared.** `factory login --harness codex` runs `codex login --device-auth` in the sandbox; the resulting `auth.json` is shared read-write by every Codex worker, so a refresh by one reaches the others. Two workers renewing at once can meet `refresh_token_reused`, a Known Limit; the cure is to log in again.
6. **`factory check` adds the harness and login checks.** The definition and key checks need `factory setup` and the clones, and move to Cycle 08.
7. **A table may adjust a built-in.** A `[harness.<name>]` table with a built-in's name replaces each key it sets and keeps the rest, so a harness's changed flags or messages are fixed in `factory.toml` without a release.
8. **The real run is Claude Code on a local repository over SSH.** A bare scratch repository on the planning machine reached over `ssh://localhost`; the owner runs `factory login --harness claude` at their terminal and approves adding the factory's key to `~/.ssh/authorized_keys`; the implementer does the rest and records the result in the ticket.
9. **The design outline approved** ("Looks good, go ahead"): the in-sandbox filling of the home, the login never on a command line, the harness and login checks outside `factory run`'s start check, `factory follow`, and the Known Limits.
10. **A rate limit is read from the harness's own error event.** Each built-in runs in its JSON output mode, and a pattern counts only inside the harness's error event: Claude's final `result` event with `is_error` true, Codex's `error` and `turn.failed` events, OpenCode's `error` event. Only a harness that exits non-zero on its own counts; a run the host ended never does. A custom harness matches raw lines. Codex's and OpenCode's logs become JSON lines, which `factory follow` shows as they are.
11. **The shared Codex login is accepted, with repair.** One Codex login is shared by all Codex workers, of every agent and repository; `factory login --harness codex` repairs the folder, `factory check` reports anything wrong in it, and a Known Limit states that a worker can replace or break it.
12. **The run's login is redacted from its log.** The host reads the run's own login when the run starts and replaces every exact occurrence in the harness's output before the log and the rate-limit check. A commit holding the login is a Known Limit.
13. **`factory login` reuses existing codes**: `usage_error` with no terminal; `cancelled` when the operator cancels; `unlock_failed` when the sign-in program exits non-zero; `sandbox_unavailable` with `factory_login` data when the tools are missing.
14. **`regex` becomes a direct dependency**, at the version `Cargo.lock` holds.
15. **No safety net for forged rate limits**: a rate-limited run still counts toward neither limit; an agent that forges its harness's error event is a Known Limit, revisited if Cycle 08's runs show it.

## Known Limits

- **Codex's shared login can be replaced or broken by any Codex worker** (decision 11): a worker of any agent or repository can delete or corrupt `auth.json`, making later Codex runs fail, or put another account's login there, sending later Codex work to that account; `factory login --harness codex` repairs the folder and signs in again, and `factory check` shows a folder holding something it should not.
- **Codex's renewal race** (decision 5): two Codex workers renewing the login at once can meet `refresh_token_reused`; the other Codex workers then fail until the operator signs in again.
- **OpenCode's refreshes are lost** (decision 2): with a provider whose login rotates its tokens, the export works until the first refresh in a run, after which later runs import a used token and fail to authenticate, though the import itself succeeds; an OpenCode login by API key does not rotate and has no such limit.
- **Claude's token** lasts a year, is in the environment of every process of a Claude run (a repository's build and tests included, which have the network), and signing in again does not revoke it: the operator revokes a leaked token in their Claude account. `factory check` fails it after 365 days.
- **A rate limit Claude ends with status 0 is missed** (U-2): the run counts as a run without progress. Cycle 08 records which.
- **A forged rate limit** (decision 15): an agent that writes its harness's error event into its harness's output and then kills it has its run counted as rate-limited, so the run counts toward neither limit.
- **A commit can hold the login** (decision 12): redaction covers the log only; an agent can also send its login over the network.
- **The sources reach workers as they are**: a setting the operator names in `home_sources`, a secret included, is in every run's home.
- **A `factory login` while `factory run` runs** makes a paused agent runnable only when the dispatcher starts again; the host's own check before a run (K-5) stops runs whose login has gone.
- **OpenCode providers whose sign-in needs a callback to `localhost`** cannot finish in the login sandbox, whose network takes no connection in.
- **The home is copied for every run**, up to 1 GiB.
- **`factory follow` renders Claude's output only**; Codex's and OpenCode's JSON lines are shown as they are.
- **No definition or key check yet** (decision 6).
- **Codex and OpenCode have not run for real**: their profiles, commands, events and patterns are pinned by library tests from their documentation and source; Cycle 08's journeys are their first real runs and sign-ins, and decision 7 lets `factory.toml` correct them.

## Open Questions

None.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | Claude's and Codex's refresh tokens rotate, so a credential file shared by isolated workers can be invalidated | decision | Decisions 1 and 5 | Claude Code's authentication and troubleshooting docs; Codex's CI auth guide and `login/src/auth/manager.rs` |
| Planning research | OpenCode 2 keeps logins in its session database; its `run` lost `--dir` and needs `--standalone` | decision | Decision 2; K-2 | OpenCode's v2 docs; `opencode run --help` 2.2.1 |
| Planning research | The script's one regex counts test output that mentions 429 as a rate limit, which escapes the rails | decision | Decision 3 | `scripts/ticket-loop:568-569` |
| Planning research | Any check added to `check()` gates `factory run` | ruling | K-8: the harness and login checks are outside the start check | `src/bin/manyhands-cli/dispatcher.rs` (`sandbox_settings`, `first_problem`) |
| Planning research | The sandbox's environment is on bubblewrap's command line, which `ps` shows | ruling | K-5: the token goes through bubblewrap's argument pipe | `src/factory/sandbox.rs` (`--setenv`), `src/factory/stage.rs` (`launch`'s `--seccomp` pipe) |
| Planning research | Codex replaces `auth.json` by a temporary file and a rename next to the link's target, so one bind-mounted file cannot take a renewal | ruling | R-2: the folder `logins/codex` mounted, with links from the home | `codex-rs/login/src/auth/storage.rs` and `storage_file.rs` |
| Planning research | Who owns the definition and key checks; a custom harness of a built-in's name; where the real run is | decision | Decisions 6, 7 and 8 | the Wave's 07b list; Cycle 07's obligation 2; the ticket's acceptance |
| Review 1 (three reviews) | 7 Blocking, 34 Important, 48 Minor, 8 owner questions | mixed | Revision 2, each finding checked; decisions 10 to 15 | `review1-07b-{source,contract,adversarial}.md` in the planning session's scratch |
| Review 1, adversarial and contract | Tool output and host-ended runs matched as rate limits escape the rails | decision | Decision 10; K-6 | `src/factory/rails.rs:92-98`, `records.rs:2644-2671` |
| Review 1, adversarial and contract | A Codex worker can replace or break the shared login | decision | Decision 11; K-7, K-8, Departure 5 | design R-2 |
| Review 1, adversarial | The run's login reaches its log | decision | Decision 12; K-5 | `src/factory/host.rs:394-408` |
| Review 1, contract | `factory login`'s result codes | decision | Decision 13; K-7 | `docs/RFC/cli-contract.md` |
| Review 1, contract | `regex` as a direct dependency; a safety net for forged limits | decision | Decisions 14 and 15 | Cycle 07's decision 9 |
| Review 1, source | `factory login` as a read never opens the terminal; a wrapper stage loops under the test program; the login shape's plumbing is private or absent | ruling | K-7 (it may prompt), K-5 (no wrapper stage), design Part E | `src/bin/manyhands-cli/catalog.rs:60-62`, `startup.rs:92-108`, `src/factory/process.rs:150-157` |
| Review 1, contract and adversarial | A failed login inside a run counted, sticking tickets | ruling | K-5: the host checks the login first, the import runs in `prepare` | Cycle 06c's decision 15 |
| Review 1, adversarial | `factory follow` decoded escape sequences, blocked for ever, picked runs with no log | ruling | K-10 | `src/factory/host.rs:297-303`, `records.rs:1155-1163` |
