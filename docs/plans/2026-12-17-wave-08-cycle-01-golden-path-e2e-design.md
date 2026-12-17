---
id: 01MA29Y630BXZE15TX403S3BJ0
title: 'Wave 08 Cycle 01 Design: Golden-Path End-To-End Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 01 Design: Golden-Path End-To-End Suite

Ticket: vh-4nrmr (`01MA27VT2WFKFC4HW19T9J51Q1`). Cycle document: [Cycle 01](../Cycles/wave-08-cycle-01-golden-path-e2e.md). Plan: [Cycle 01 implementation plan](2026-12-17-wave-08-cycle-01-golden-path-e2e-implementation.md).

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-10 is built. It adds one test target and changes no product code, no existing test and no shared test support. It adds no verb, result code or schema. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- File and line references are to origin/main `016650d3` (2026-12-16).
- "The server" is the journey's `SshRemoteFixture`; "the bare repository" is `server.repository_path()`.
- "A clone" is a Git checkout made by the test, plus the `CliEnv` (home and data directory) that the CLI runs with for it. A clone stands for one person on one machine.
- Every CLI call in this design runs as `manyhands-cli --json --non-interactive <verb> …` through the driver of Part B.
- Ruling numbers R-n are this design's.

## Baseline Facts

F-1. **Test targets.** Integration targets with the default harness are auto-discovered from `tests/*.rs`; `Cargo.toml` declares only the `harness = false` targets (`Cargo.toml:63-105`) and `editor_feasibility` (`:107-110`). A target includes the shared support with `mod support;` (`tests/cli.rs:13`); `tests/support/mod.rs:1` is `#![allow(dead_code)]` and declares `pub mod cli`, `pub mod git_home` and the rest (`:22-40`).

F-2. **The CLI driver support.** `CliEnv::new(data: PathBuf)` (`tests/support/cli.rs:33`) owns a temporary `home` and a data directory. `cli_environment` (`:107`) gives the child its own `MANYHANDS_DATA_DIR`, `MANYHANDS_FACTORY_DIR`, `HOME`, `USERPROFILE`, XDG and `APPDATA` directories, `GIT_CONFIG_NOSYSTEM` and `GIT_CONFIG_GLOBAL`, strips `GIT_*`, `SSH_*` and `GCM_*`, and runs it with the home as its directory. `cli_command` (`:80`) runs the child under `setsid` on Unix, so it has no terminal. `run_cli_with_stdin(args, env, stdin)` (`:165`) and `collect_cli` (`:180`, a 30-second limit per call) return `CliRun { stdout, stderr, status }`. `json(&CliRun)` (`:235`) requires an empty stderr and exactly one JSON line. Nothing in it changes the test process's own environment.

F-3. **The server.** `SshRemoteFixture::start()` (`tests/support/ssh_remote.rs:285`) makes a bare repository whose `main` holds one commit of its own (`:298-314`), generates a client key and a host key in-process, binds `127.0.0.1:0`, and runs a `russh` server on its own two-thread Tokio runtime (`:322-378`). Its state is per fixture; it sets no environment variable and no process-wide Git option. Its API: `url()` (`:538`, `ssh://fixture@<address>/fixture.git`), `address()` (`:545`), `host_identity()` (`:548`), `client_key_path()` (`:611`, the one client key it allows), `repository_path()` (`:620`), `rotate_host_key()` (`:623`), `receive_updates()` (`:433`). It spawns `git upload-pack` and `git receive-pack` as children with the test process's environment (`tests/support/ssh_server.rs:235`).

F-4. **Its coupling.** `ssh_remote.rs` uses `crate::repository::transport::HostKeyIdentity` (`:7`) and `crate::ssh_harness::signals` (`:329`); `ssh_harness.rs` uses `crate::runtime` (`:20`). `ssh_harness.rs` also uses `super::ssh_privacy` (`:193`, `:261-263`), and `ssh_privacy.rs` uses `super::ssh_remote` (`:3`). So every SSH target mounts all three at its crate root, with `pub use manyhands::{repository, runtime};` (`tests/cli_remote.rs:2`, `:28-33`; the smallest is `tests/remote_observation.rs:16-21`). All three begin `#![allow(dead_code)]` (`ssh_remote.rs:2`, `ssh_harness.rs:2`, `ssh_privacy.rs:2`). Targets that return `Result<_, FixtureError>` carry `#![allow(clippy::result_large_err)]` (`tests/document_promotion.rs:3`).

F-5. **Why the SSH targets have their own runner.** `ssh_harness::initialize()` (`tests/support/ssh_harness.rs:13-46`) sets libgit2's process-wide transport timeouts (`src/runtime.rs:25-35`), which must happen before any thread exists, for a test process that itself connects over SSH. `signals::run_case` (`tests/support/ssh_signals.rs:34-45`) blocks SIGCHLD on the case's thread, because the server's Git helpers' exits interrupted the in-process libgit2 client's connect (EINTR; `docs/Cycles/wave-02-cycle-03-authenticated-ssh-transport.md:209-222`). `signals` is `pub(crate)` (`ssh_harness.rs:3-4`), and so is `run_case`. The CLI binary initialises its own transport (`src/bin/manyhands-cli.rs:103`).

F-6. **Git isolation in a libtest target.** `support::git_home::isolated()` (`tests/support/git_home.rs:93`) points the test process's libgit2 configuration search path at a directory of its own, once per process; every test of a target that uses it calls it first (`:6-9`).

F-7. **IDs.** Item and comment IDs: `manyhands::canonical::ItemId::generate()` (`src/canonical.rs:26-29`). Request IDs: `manyhands::repository::RequestId::new()` (as `tests/support/cli_pair.rs:261`).

F-8. **The CLI behaviour the journeys follow**, with the existing test each step can copy:

| Step | Existing test to copy |
| --- | --- |
| `key import` (`private_key_path`), `key select --key-id` | `tests/support/cli_pair.rs:164-195` |
| `repo enable` with `identity`, prepare and confirm | `tests/cli_remote/lifecycle.rs:318-348` |
| `repo create` in an empty directory | `tests/cli_remote/journeys.rs:47-83` (`onboard`, `existing == false`) |
| `remote add`, `remote select` | `tests/cli_remote/journeys.rs:84-104` |
| `host observe`, then `host approve` from its `presented_*` values | `tests/cli_remote/journeys.rs:154-187` |
| `poll once`, `primary_missing`, `primary_ahead_of_remote` then `repo sync` | `tests/cli_remote/polling.rs:1311-1349`, `:1432-1483` |
| `comment add` published (`assert_saved`) | `tests/cli_remote/collaboration.rs:327-366` |
| `document create`, `save`, `promote` published | `tests/cli_remote/journeys_c5.rs:453-573` |
| `ticket close` published, `made_ready` | `tests/cli_remote/journeys_c5.rs:744-838` |
| close and promote with no remote, then `repo sync` | `tests/cli_remote/journeys_c5.rs:577-730` |
| a second clone's poll, `comment list` | `tests/cli_remote/journeys_c5.rs:295-384` |
| `poll once --retire-completed`, `context retire` | `tests/cli_remote/retirement.rs:42-316` |
| `host replace` after `rotate_host_key` | `tests/cli_remote/hosts.rs:463-497` |
| `repo sync` refused, request kept `accepted` | `tests/cli_remote/exits.rs:40-108` |
| `poll once` with a protected key | `tests/cli_remote/polling.rs:943-979` |
| a key encrypted with one bcrypt round | `tests/remote_polling.rs:465-483` |

F-9. **Documented behaviour with no binary test**: an imported protected key "imports fine; it fails later with `unlock_required` when used" (`skills/manyhands-keys-and-hosts/SKILL.md:66`); `comment add` with a protected key is `partial`, `unlock_required`, exit 4, the comment saved (`skills/manyhands-comments/SKILL.md`, "What the answer tells you"); after the person pushes main to an empty remote, `poll once` "should read `current` (not verified; expected)" (`skills/manyhands-getting-started/SKILL.md`, step 6).

F-10. **The list.** AGENTS.md's fast-tier command lists its targets at `AGENTS.md:54-65`; `--test drafts` begins line 56. A factory worker may not change CI files (`.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode), so the Build workflow's list (`.github/workflows/build.yml:127`) is Cycle 02's.

F-11. **`ticket list` filters.** `--ready` and `--blocked` (each conflicts with the other) and `--closure <open|closed|closing|all>` (default `all`), from `manyhands-cli ticket list --help` at `016650d3`.

## Part A: The Target (K-1)

`tests/e2e.rs` is the crate root:

```rust
//! End-to-end journeys: the CLI binary against an in-process SSH server.
#![allow(clippy::result_large_err)]
pub use manyhands::{repository, runtime};
#[path = "support/ssh_harness.rs"]
mod ssh_harness;
#[path = "support/ssh_privacy.rs"]
mod ssh_privacy;
#[path = "support/ssh_remote.rs"]
mod ssh_remote;
mod support;
#[path = "e2e/driver.rs"]
mod driver;
#[path = "e2e/golden_path.rs"]
mod golden_path;
#[path = "e2e/new_repository.rs"]
mod new_repository;
#[path = "e2e/offline.rs"]
mod offline;
#[path = "e2e/collaborator.rs"]
mod collaborator;
#[path = "e2e/refusals.rs"]
mod refusals;
```

Each journey file holds one `#[test]` function. Its body is:

```rust
#[test]
fn the_golden_path() {
    support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| {
        // the journey
        Ok(())
    })
    .unwrap();
}
```

The exact names (R-11): `golden_path::the_golden_path`, `new_repository::a_new_repository_shared_the_documented_way`, `offline::closed_and_promoted_offline_then_published`, `collaborator::two_clones_share_and_retire`, `refusals::refusals_and_a_changed_host_key`.

## Part B: The Driver

`tests/e2e/driver.rs` holds what every journey shares. Its names are this design's; the plan's tasks may add private helpers, but not change these.

- `pub struct Clone { pub env: CliEnv, pub root: PathBuf, _dir: tempfile::TempDir }`. `Clone::git(server, name)` makes a Git clone of the bare repository by its path with `git2::Repository::clone`, sets `origin`'s URL to `server.url()` with `remote_set_url`, and writes `<home>/.gitconfig` with `[core]\n\tautocrlf = false\n` (as `tests/cli_remote/lifecycle.rs:318-321`). `Clone::empty(name)` makes an empty directory and its `CliEnv`, for `repo create`.
- `Clone::call(&self, args: &[&str], input: Option<&Value>, code: &str, status: i32) -> Value` runs `manyhands-cli --json --non-interactive <args>`, with `--input -` and the input on stdin when there is one, through `run_cli_with_stdin`, and asserts the exit status, `json()`'s rules and `code`. On a failed assertion it panics with the arguments and the whole output.
- `Clone::ok(args, input) -> Value` is `call(…, "ok", 0)`.
- `Clone::confirmed(args, input) -> Value` runs `args` with `--prepare`, then with `--request-id <new> --confirm <data.confirmation_id>`, and asserts `ok`, exit 0, for both.
- `Clone::repo(&self) -> &str` is the root as a string, for `--repo`.
- `new_id() -> String` (`ItemId::generate()`) and `new_request() -> String` (`RequestId::new()`) (R-7).
- `Clone::onboard(&self, server)` does, in this order (R-12): `key import` of `server.client_key_path()` and `key select` (R-4); `repo enable` with `primary_branch` `main` and an identity, confirmed; `remote select` `origin`, expecting `ok` when the clone's configuration selects no remote and `already_applied` when it does; `host observe`, asserting that `presented_fingerprint` is `server.host_identity()`'s and `pinned_fingerprint` is null, then `host approve` confirmed with its values (R-5); `poll once`; and `repo sync` when the poll leaves main ahead of the remote's. It returns nothing; each call asserts its own answer.
- `Remote<'a>(&'a SshRemoteFixture)` reads the bare repository by path (R-9): `branch(name) -> Option<git2::Oid>`, `file(branch, path) -> Option<String>`.

## Part C: The Journeys (K-2 to K-6)

Each journey starts its own server with `SshRemoteFixture::start()?` and makes its own clones. Every step below asserts the answer's `code` and exit status; the parenthesised fields are the further assertions that make the step's effect observable.

**Journey 1, `golden_path` (K-2).**

1. `Clone::git(&server, "a")`, then `onboard`. Then `repo inspect` (`data.registered` true, `data.configuration.publication_remote` `origin`).
2. `ticket create` with a new item ID, title, `type` `task`, `status` `open` (`data.slug` present, `effects.checkpoint` `committed`).
3. `ticket show` (take `data.observation`), then `ticket save` with a new `status` and `body` (`ok`); `ticket show` reads the new values.
4. `comment add` on the ticket (`effects.publication` `published`); the server's ticket branch now holds the comment file `.manyhands/comments/<ticket>/<comment>.md`.
5. `document create` at `docs/e2e/guide.md`, then `document show` and `document save` of a new body.
6. `ticket list` (the ticket is in `data.items`) and `ticket list --closure open` (the same).
7. `ticket close` confirmed (`effects.publication` `published`, `data.cleanup` `complete`); the server's main branch holds `.manyhands/tickets/<ticket>/ticket.md` with `closed_at`, and the server has no `manyhands/ticket/<ticket>` branch.
8. `document promote` confirmed (`effects.publication` `published`); the server's main branch holds `docs/e2e/guide.md` with the saved body, and the server has no `manyhands/document/<document>` branch.
9. `ticket list --closure closed` holds the ticket; `repo inspect` lists no `operations`.

**Journey 2, `new_repository` (K-3).**

1. Start the server and delete the bare repository's `refs/heads/main` by path (R-13), so the remote is empty.
2. `Clone::empty("new")`; `repo create` with `primary_branch` `main` and an identity, confirmed. `ticket create`. `remote add` `origin` with `server.url()`.
3. The person's push (R-13): the test pushes the clone's `refs/heads/main` to the bare repository by path with `git2`. The server's main branch now equals the clone's.
4. `key import` and `key select`; `remote select` `origin`; `host observe` and `host approve`; `poll once` (U-2); `repo sync` if main is ahead.
5. `ticket close` confirmed (`effects.publication` `published`); the server's main branch holds the closed ticket.

**Journey 3, `offline` (K-4).**

1. `Clone::git(&server, "a")`; `repo enable` with an identity and no `publication_remote`, confirmed; no key, no remote selected.
2. `ticket create`, then `ticket close` confirmed (`effects.publication` `pending`, `data.publication_pending` `no_publication_remote`).
3. `document create`, then `document promote` confirmed (`effects.publication` `pending`).
4. `key import`, `key select`, `remote select` `origin` (`ok`), `host observe`, `host approve`, `poll once`, then `repo sync` (`effects.publication` `published`).
5. The server's main branch holds the closed ticket and the promoted document.

**Journey 4, `collaborator` (K-5).**

1. Clone A: `Clone::git(&server, "a")` and `onboard` (A's `repo sync` publishes main with its configuration).
2. A: `ticket create`, then `comment add` (`published`); the server holds A's ticket branch.
3. Clone B: `Clone::git(&server, "b")` after step 2, so it holds A's configuration; `onboard` (its `remote select` answers `already_applied`). B imports the same key file (R-4).
4. B: `poll once`; its targets name A's ticket (`disposition` `materialized`) (U-3). `ticket show` of A's ticket reads its title; `comment list` holds A's comment.
5. B: `comment add` with `parent_id` A's comment (`published`).
6. A: `poll once`; `comment list` holds B's reply at `depth` 1.
7. A: `ticket close` confirmed (`published`).
8. B: `poll once` (the ticket's context reported `closed`, and B's worktree `.manyhands/worktrees/<ticket>` still there); then `poll once --retire-completed` (`data.completion` `completed`, a retirement with `state` `retired`); B's `ticket show` reads `closure.state` `closed` and `context.kind` `primary`, and the worktree is gone.

**Journey 5, `refusals` (K-6).** On clone A, `onboard`ed:

1. Stale save: `ticket create` ticket X; `ticket show` (observation O); `ticket save` with O (`ok`); `ticket save` with O again and a different body: `external_change`, exit 3; X's branch tip in the clone is the same before and after the refused save.
2. Dependencies: `ticket create` ticket P; `ticket create` ticket Q with `deps` `[P]`. `ticket list --ready` holds P and not Q; `ticket list --blocked` holds Q. `ticket close` of P confirmed: `data.made_ready` holds Q. `ticket list --ready` holds Q.
3. Changed host key: `server.rotate_host_key()`; with request ID S, `repo sync`: `host_replacement_required`, exit 3, and `server.receive_updates()` is unchanged. `host observe`: `presented_fingerprint` differs from `pinned_fingerprint`. `host replace` confirmed, its input the observed values plus `old_fingerprint` (as `tests/cli_remote/hosts.rs:463-497`). `repo sync` again with request ID S: `ok` (U-4).
4. Protected key, last: write an encrypted copy of `server.client_key_path()` with one bcrypt round and a passphrase the test keeps (R-8) into the journey's temporary directory, with its public key beside it; `key import` it with both paths and `key select` it. `poll once`: `unlock_required`, exit 3. `comment add` on X: `partial`, `unlock_required`, exit 4 (U-5); the server's branch of X is unchanged, and the clone's `comment list` holds the comment.

## Part D: Measurements (K-8)

After the five journeys pass, the implementer, with no other cargo command running in its clone:

1. Appends one line to a comment in `src/lib.rs` (or any library file) and runs `time devenv shell -- cargo test --all-features --locked --test e2e --no-run`; reverts the line.
2. Runs `time devenv shell -- cargo test --all-features --locked --test e2e` twice (the build done), and records both wall-clock times and libtest's `finished in` time.
3. Runs `devenv shell -- cargo test --all-features --locked --test e2e -- --test-threads=1` once and records the serial time, so Cycle 02 knows what parallelism buys.

It records the results, the commit, and the conditions (factory worker or session, and any other load it knows of) in one ticket comment. Bash's `time` keyword is used; `/usr/bin/time` is not installed on the owner's machine.

## Part E: The List (K-9)

AGENTS.md: in the fast-tier command, add `--test e2e` after `--test drafts` (line 56), keeping the line breaks within the code block's width. Nothing else in AGENTS.md changes: Cycle 02 rewrites the section.

## Testing

The target is the test. Every journey step asserts the CLI's `code` and exit status, and every publishing step also asserts what the server holds (R-9), so a regression in a flow fails the journey at that step with the call's whole output.

Between steps an implementer runs only the journey it is writing, by exact name: `devenv shell -- cargo test --all-features --locked --test e2e <module>::<test> -- --exact`. At review-ready it runs the static gates and the whole `e2e` target, which is the CI tier. No other target is affected: nothing under `src/` or `tests/support/` changes, so AGENTS.md's SSH-tier table selects nothing (R-10).

## Named Edits To Pre-Existing Tests

None. The Cycle adds files under `tests/e2e/` and `tests/e2e.rs`, and edits no existing file under `tests/` (K-7). Proof: the plan's final task checks `git diff --stat origin/main...HEAD -- tests/ src/` lists only the new files.

## Document Amendments

- AGENTS.md: the fast-tier list gains `--test e2e` (Part E). Cycle 02 rewrites the section and adds the target to the Build workflow.
- Wave 08 document: Cycle 01's boxes ticked at close, by whoever closes it.

## Rulings

R-1. **A libtest target, with a fallback.** The journeys run as ordinary `#[test]`s, in parallel, so the target needs no custom runner and Cycle 03's nextest runs it as it is. Cost if wrong: Task 1's checkpoint shows the fixture failing under libtest (an EINTR, a hang, a Git error explained by F-5). Then, pre-approved: the target becomes `harness = false` with a `[[test]]` entry and a `main` that calls `ssh_harness::initialize()` and `ssh_harness::run(&CASES)`, exactly as `tests/cli_remote.rs:103-126`, each journey a `Case`; the journeys run serially in child processes, slower but still five; the Task 1 comment records why.

R-2. **Signal guard and Git home.** Each journey calls `support::git_home::isolated()` first and runs its body inside `ssh_harness::signals::run_case`, as the SSH harness runs each case (F-5, F-6). Cost if wrong: EINTR flakes in a CLI child's pipes or waits, or the developer's Git configuration in the test's own Git calls.

R-3. **No SSH in the test process.** Every SSH connection is the CLI's. The test uses `git2` only locally, by path: to clone the bare repository, to delete its main branch (journey 2), to push the first main branch (journey 2), and to read it (R-9). So `ssh_harness::initialize()` is not needed. Cost if wrong: an in-process SSH clone would need libgit2's transport set up before threads (F-5), which a libtest target cannot do.

R-4. **One key file per server.** The server allows one client key (`client_key_path()`, F-3). Every clone of a journey imports that file by `private_key_path`, as `tests/support/cli_pair.rs:164-195` does, into its own data directory. The protected key of journey 5 is a copy of the same key, so the server accepts it once unlocked.

R-5. **Host trust as a person sees it.** `host approve`'s input comes from `host observe`'s `presented_*` values (as `tests/cli_remote/journeys.rs:154-187`), and the test checks them against `server.host_identity()`, rather than building them from the fixture (`host_input`).

R-6. **No golden files.** The journeys assert fields, not whole outputs: the contract tests already pin the bytes, and AGENTS.md allows one golden fixture per output format.

R-7. **IDs in-process.** Item and comment IDs and request IDs are minted in the test (F-7), as the existing CLI tests do, not with `id new`.

R-8. **The protected key.** Encrypted with `ssh_key::Cipher::Aes256Ctr` and `ssh_key::Kdf::Bcrypt { salt, rounds: 1 }`, as `tests/remote_polling.rs:465-483`, so the test stays fast; the passphrase is a constant of the test and is never given to the CLI. Its public half is written with `PublicKey::to_openssh` beside it and imported as `public_key_path`.

R-9. **What the server holds.** Read from the bare repository by path with `git2`: a branch's tip, and a file's text at a branch's tip. A closed ticket is checked by its `ticket.md` on the server's main branch holding a `closed_at:` line; a promoted document by its path and body on the server's main branch; a deleted branch by its absence.

R-10. **Product deviations stop the work.** If a step answers other than this design says, and the design's expectation matches a skill, the implementer does not change product code and does not loosen the assertion: it records the step, the request and the answer in a ticket comment and sets `waiting` for the owner (K-7). If the design's expectation was the design's own error (a field name, an order the skills put differently), it corrects the journey and says so in its next comment.

R-11. **Names and layout** are Part A's; the plan's commands use them.

R-12. **Onboarding order.** Key, then `repo enable`, then `remote select`, then host trust, then the first poll: the getting-started skill's order (`skills/manyhands-getting-started/SKILL.md`, "The order is key, then repository, then remote, then host pin").

R-13. **The empty remote and the person's push.** Journey 2 deletes the bare repository's `refs/heads/main` before any CLI call, and later pushes the clone's main to it by path with `git2` (`Repository::remote_anonymous(<bare path>)`, `push(&["refs/heads/main:refs/heads/main"], None)`). This stands for the person's own `git push` that the skills ask for (Wave decision 9). When vh-km5zg lands, this step goes.

R-14. **Platforms.** No `cfg` gate in the target. Every clone's home holds `core.autocrlf = false`. Paths reach the CLI as UTF-8 strings. The journeys are first run on macOS and Windows by Cycle 02.

R-15. **The record.** The factory implements this Cycle, so its record is the ticket's comments (the working-on-a-ticket skill's factory mode): the start comment, a comment at Task 1's checkpoint, the measurements, and the review-ready evidence. No separate ledger file.

## Unverified

- U-1. That the server runs under libtest's threads with R-2's guard. Checked first, in Task 1; R-1's fallback if not.
- U-2. That `poll once` after the person's push reads the server's main branch `current` or `fast_forwarded`, and that `remote select`'s commit then makes main ahead so `repo sync` publishes it (F-9; the skills expect it).
- U-3. That B's `poll once` materializes a ticket that A published only on its own branch, and B's `ticket show` reads it (the existing binary journey puts the ticket on main: `tests/cli_remote/journeys_c5.rs:295`; the library's polling materializes contexts).
- U-4. That the same `repo sync` request completes after `host replace` (`tests/cli_remote/exits.rs:40-108` shows the refused request stays `accepted`; `tests/cli_remote/lifecycle.rs:1346-1367` shows a close's same request finishing after `host replace`).
- U-5. That `comment add` with the protected key answers `partial`, `unlock_required`, exit 4, with the comment saved (F-9).
- U-6. The run time (K-8).

An unverified expectation that fails is a finding under R-10.

## Alternatives Rejected

- **A container remote** (testcontainers): Wave decision 3.
- **The SSH harness** (`harness = false`, serial child processes): a custom runner, no parallelism and no nextest today; kept only as R-1's fallback.
- **New cases in `cli_remote`**: that target is serial under the SSH harness and is part of the regression suite, not the CI tier.
- **`CliPair`** (`tests/support/cli_pair.rs`): it clones over SSH in the test process (`:148-152`), which needs R-3's initialization, and it needs `cli_remote.rs`'s crate-root helpers.
- **One journey for everything**: a failure early would hide every later flow, and one journey cannot run in parallel.

## Risks

- **A journey finds a product defect.** That is the suite's purpose, but a factory worker then waits on the owner (R-10). The Unverified list names where it is most likely.
- **The server's Git helpers inherit the test process's environment** (F-3), including the developer's `HOME` and Git configuration on the owner's machine; the SSH targets isolate it in their child processes, and this target does not. Changing the fixture is outside this Cycle (K-7). A clean environment in CI and in the factory makes this a local-only risk; a failure that only the owner's machine shows points here first.
- **Load.** Five journeys, each with a server of two threads and a CLI child at a time, run in parallel; the CLI's 30-second limit per call (F-2) bounds a hang.
