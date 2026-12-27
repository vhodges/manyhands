---
id: 01MA29Y630BXZE15TX403S3BJ0
title: 'Wave 08 Cycle 01 Design: Golden-Path End-To-End Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 01 Design: Golden-Path End-To-End Suite

Ticket: vh-4nrmr (`01MA27VT2WFKFC4HW19T9J51Q1`). Cycle document: [Cycle 01](../Cycles/wave-08-cycle-01-golden-path-e2e.md). Plan: [Cycle 01 implementation plan](2026-12-17-wave-08-cycle-01-golden-path-e2e-implementation.md).

Status: **approved**, 2026-12-17 (decision 10): revision 3 (Cycle document `96546818`, design `91cbbff9`, plan `0316a732`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. No named edit to an existing test. Execution: this project's factory (decision 10). Implementation: authorized, 2026-12-17 (decision 11). Nothing has been run yet.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-10 is built. It adds one test target and changes no product code, no existing test and no shared test support. It adds no verb, result code or schema. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- File and line references are to main `016650d3` (2026-12-16). A factory clone has `main` and the ticket's branch, and no `origin`.
- "The server" is the journey's `SshRemoteFixture`; "the bare repository" is `server.repository_path()`.
- "A checkout" is a Git working copy made by the test, plus the `CliEnv` (home and data directory) the CLI runs with for it: one person on one machine.
- Every CLI call runs as `manyhands-cli --json --non-interactive <verb> …` through the driver of Part B.
- **Stop steps and record steps** (Cycle decision 8). A *stop step* expects what a skill states as verified, or what an existing test cited here asserts: if the CLI answers otherwise, the implementer stops (R-10). A *record step* expects what a skill itself marks "not verified" or "expected"; it is marked **(record)** below: the journey asserts what the CLI actually answers and the implementer records it (R-10). Every step not marked **(record)** is a stop step.
- "J1.4" is journey 1, step 4. Ruling numbers R-n are this design's.

## Baseline Facts

F-1. **Test targets.** Integration targets with the default harness are auto-discovered from `tests/*.rs`; `Cargo.toml` declares only the `harness = false` targets (`Cargo.toml:63-105`) and `editor_feasibility` (`:107-110`). A target includes the shared support with `mod support;` (`tests/cli.rs:13`); `tests/support/mod.rs:1` is `#![allow(dead_code)]` and declares `pub mod cli`, `pub mod git_home` and the rest (`:22-40`). The package is edition 2024 (`Cargo.toml:4`), so a submodule names the support as `crate::support::…`. There is no `rustfmt.toml`, so `cargo fmt` sorts a crate root's `mod` items (compare `tests/cli_remote.rs:3-33`).

F-2. **The CLI driver support.** `CliEnv::new(data: PathBuf)` (`tests/support/cli.rs:33`) owns a temporary `home` and a data directory. `cli_environment` (`:107`) gives the child its own `MANYHANDS_DATA_DIR`, `MANYHANDS_FACTORY_DIR`, `HOME`, `USERPROFILE`, XDG and `APPDATA` directories, `GIT_CONFIG_NOSYSTEM` and `GIT_CONFIG_GLOBAL`, strips `GIT_*`, `SSH_*` and `GCM_*`, and runs it with the home as its directory. `cli_command` (`:80`) runs the child under `setsid` on Unix, so it has no terminal. `run_cli_with_stdin(args, env, stdin)` (`:165`) and `collect_cli` (`:180`, a 30-second limit per call) return `CliRun { stdout, stderr, status }`. `json(&CliRun)` (`:235-247`) requires an empty stderr and exactly one JSON line, and on a non-empty stderr panics showing only stderr. Nothing in it changes the test process's own environment.

F-3. **The server.** `SshRemoteFixture::start()` (`tests/support/ssh_remote.rs:285`) makes a bare repository whose `main` holds one commit of its own and no Manyhands configuration (`:298-314`), generates a client key and a host key in-process, binds `127.0.0.1:0`, and runs a `russh` server on its own two-thread Tokio runtime (`:322-378`). Its state is per fixture; it sets no environment variable and no process-wide Git option. Its API: `url()` (`:538`), `address()` (`:545`), `host_identity()` (`:548`; its `sha256` is what `host observe` presents, `tests/cli_remote/journeys.rs:156-159`), `client_key_path()` (`:611`, the one client key it allows), `repository_path()` (`:620`), `rotate_host_key()` (`:623`), `receive_updates()` (`:433`). It spawns `git upload-pack` and `git receive-pack` as children with the test process's environment (`tests/support/ssh_server.rs:235`). Deleting a reference of the bare repository with `git2::Reference::delete` works (as `ssh_remote.rs:279-281` does).

F-4. **Its coupling.** `ssh_remote.rs` uses `crate::repository::transport::HostKeyIdentity` (`:7`) and `crate::ssh_harness::signals` (`:329`); `ssh_harness.rs` uses `crate::runtime` (`:20`) and `super::ssh_privacy` (`:193`, `:261-263`); `ssh_privacy.rs` uses `super::ssh_remote` (`:3`). So every SSH target mounts all three at its crate root, with `manyhands`'s `repository` and `runtime` in scope there (`tests/cli_remote.rs:2`, `:28-33`; the smallest is `tests/remote_observation.rs:16-21`). All three begin `#![allow(dead_code)]` (`ssh_remote.rs:2`, `ssh_harness.rs:2`, `ssh_privacy.rs:2`). Targets that return `Result<_, FixtureError>` carry `#![allow(clippy::result_large_err)]` (`tests/document_promotion.rs:3`).

F-5. **Why the SSH targets have their own runner.** `ssh_harness::initialize()` (`tests/support/ssh_harness.rs:13-46`) sets libgit2's process-wide transport timeouts (`src/runtime.rs:25-35`), which must happen before any thread exists, for a test process that itself connects over SSH. `signals::run_case` (`tests/support/ssh_signals.rs:34-45`) blocks SIGCHLD on the case's thread, because the server's Git helpers' exits interrupted the in-process libgit2 client's connect (EINTR; `docs/Cycles/wave-02-cycle-03-authenticated-ssh-transport.md:209-222`). `signals` and `run_case` are `pub(crate)` (`ssh_harness.rs:3-4`). The mask is per thread, threads spawned from the case thread inherit it, and Rust's `Command` resets a child's mask. The CLI binary initialises its own transport (`src/bin/manyhands-cli.rs:103`).

F-6. **Git isolation in a libtest target.** `support::git_home::isolated()` (`tests/support/git_home.rs:93`) points the test process's libgit2 configuration search path at a directory of its own, once per process; every test of a target that uses it calls it first (`:6-9`).

F-7. **IDs.** Item and comment IDs: `manyhands::canonical::ItemId::generate()` (`src/canonical.rs:26-29`). Request IDs: `manyhands::repository::RequestId::new()` (as `tests/support/cli_pair.rs:261`).

F-8. **Request IDs on the command line.** A non-interactive mutation needs `--request-id` unless it runs with `--prepare`, and `--prepare` refuses `--request-id` and `--confirm` (`src/bin/manyhands-cli/parse.rs:334-349`). Read verbs take no `--request-id`.

F-9. **The CLI behaviour the journeys follow**, with the existing test each step copies:

| Step | Existing test to copy |
| --- | --- |
| `key import` (`private_key_path`), `key select --key-id` | `tests/support/cli_pair.rs:164-195` |
| `repo enable` with `identity`, prepare and confirm | `tests/cli_remote/lifecycle.rs:318-348` |
| `repo identity-set` on a clone that has a configuration | `tests/support/cli_pair.rs:103-118` |
| `repo create` in an empty directory | `tests/cli_remote/journeys.rs:47-83` (`onboard`, `existing == false`) |
| `remote add`, `remote select` | `tests/cli_remote/journeys.rs:84-104` |
| `host observe`, then `host approve` from its `presented_*` values | `tests/cli_remote/journeys.rs:154-187` |
| `poll once`, `primary_missing`, `primary_ahead_of_remote` then `repo sync` | `tests/cli_remote/polling.rs:1311-1349`, `:1432-1483` |
| `comment add` published (`assert_saved`) | `tests/cli_remote/collaboration.rs:327-366` |
| `document create`, `save`, `promote` published | `tests/cli_remote/journeys_c5.rs:453-573` |
| `ticket close` published, `made_ready` | `tests/cli_remote/journeys_c5.rs:744-838` |
| a finished close or promote: local branch and worktree gone | `tests/cli_remote/lifecycle.rs:508-524` (`finished_once`) |
| close and promote with no remote, then `repo sync` | `tests/cli_remote/journeys_c5.rs:577-730` |
| a second clone's poll, `comment list` | `tests/cli_remote/journeys_c5.rs:295-384` |
| `poll once --retire-completed`, `context retire` | `tests/cli_remote/retirement.rs:42-316` |
| a close stopped by a rotated host key, `host replace`, the same request again | `tests/cli_remote/lifecycle.rs:1340-1365` |
| `host replace` input with `old_fingerprint` | `tests/cli_remote/hosts.rs:463-497` |
| `poll once` with a protected key | `tests/cli_remote/polling.rs:943-979` |
| a key encrypted with one bcrypt round | `tests/remote_polling.rs:465-483` |

F-10. **Answers the skills and code state.** `poll once` answers `ok` and reports each ref's `disposition` in `data.targets[]`: `fast_forwarded`, `materialized`, `current`, `local_ahead`, `closed` and others (`skills/manyhands-polling-and-index/SKILL.md:36-46`). A close's result has `data.publication` (`published`, or `pending` with `data.publication_pending` `no_publication_remote`), `data.cleanup` `complete`, and `data.made_ready` entries `{id, slug}` (`skills/manyhands-tickets/SKILL.md`, "Reading the answer"; `src/repository/mutation/dto.rs:1789-1826`); a close's prepare with no remote has `details.publication` `pending_no_remote`. A clone that already has a Manyhands configuration keeps its identity `required` after `repo enable` and needs `repo identity-set` (`skills/manyhands-repositories/SKILL.md`, "Onboarding a clone"). An imported protected key "imports fine; it fails later with `unlock_required` when used" (`skills/manyhands-keys-and-hosts/SKILL.md:66`). A close stopped by a host-key change keeps its request `accepted`, and after `host replace` the same request, sent again without `--confirm`, finishes it (`tests/cli_remote/lifecycle.rs:1340-1365`).

F-11. **What no skill verifies** (record steps): the empty remote's first poll reporting `refs/heads/main` `history_unknown`, and the poll after the person's push reading it `current` ("not verified; expected", `skills/manyhands-getting-started/SKILL.md`, step 6); `comment add` with a protected key answering `partial`, `unlock_required`, exit 4 (the comments skill's table; no binary test); and a second clone materializing a ticket that exists only on its own branch (the existing binary journey puts it on main: `tests/cli_remote/journeys_c5.rs:295`).

F-12. **The list.** AGENTS.md's fast-tier command lists its targets at `AGENTS.md:54-65`; `--test drafts` begins line 56. AGENTS.md puts a target that uses `tests/support/ssh_harness.rs` in the SSH tier (`:67-68`). A factory worker may not change CI files (`.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode; `src/factory/paths.rs:253-286`), so the Build workflow's list (`.github/workflows/build.yml:127`) is Cycle 02's.

F-13. **`ticket list` filters.** `--ready` and `--blocked` (each conflicts with the other) and `--closure <open|closed|closing|all>` (default `all`), from `manyhands-cli ticket list --help` at `016650d3`.

## Part A: The Target (K-1)

`tests/e2e.rs` is the crate root. Its content, before `cargo fmt` sorts the `mod` items:

```rust
//! End-to-end journeys: the CLI binary against an in-process SSH server.
#![allow(clippy::result_large_err)]
pub use manyhands::{repository, runtime};
mod support;
#[path = "support/ssh_harness.rs"]
mod ssh_harness;
#[path = "support/ssh_privacy.rs"]
mod ssh_privacy;
#[path = "support/ssh_remote.rs"]
mod ssh_remote;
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

Every `mod` line for a file under `tests/e2e/` carries its `#[path]`: without it the module would resolve to `tests/<name>.rs`, which Cargo would also build as a target of its own. Each journey file holds one `#[test]` function:

```rust
#[test]
fn the_golden_path() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| {
        // the journey
        Ok(())
    })
    .unwrap();
}
```

The exact names (R-11): `golden_path::the_golden_path`, `new_repository::a_new_repository_shared_the_documented_way`, `offline::closed_and_promoted_offline_then_published`, `collaborator::two_clones_share_and_retire`, `refusals::refusals_and_a_changed_host_key`.

## Part B: The Driver

`tests/e2e/driver.rs` begins `#![allow(dead_code)]`, as the support modules do (F-1), and holds what every journey shares. Its names are this design's; a task may add private helpers, not change these.

- `pub struct Checkout { pub env: CliEnv, pub root: PathBuf, _dir: tempfile::TempDir }` (not `Clone`, which would shadow the prelude's trait).
- `Checkout::git(server, name) -> Checkout` clones the bare repository by its path with `git2::Repository::clone`, sets `origin`'s URL to `server.url()` with `remote_set_url`, and writes `<home>/.gitconfig` with `[core]\n\tautocrlf = false\n` (as `tests/cli_remote/lifecycle.rs:318-321`). `Checkout::empty(name) -> Checkout` makes an empty directory and its `CliEnv` with the same `.gitconfig`, for `repo create`.
- `Checkout::call(&self, args, input: Option<&Value>, code: &str, status: i32) -> Value` runs `manyhands-cli --json --non-interactive <args>`, with `--input -` and the input on stdin when there is one, through `run_cli_with_stdin`. It first checks the raw `CliRun`: exit status `status`, empty stderr, and `code` in stdout's JSON; if any differs it panics with the arguments, the input, stdout and stderr. Then it returns `json()` of the run. It is for reads and for `--prepare`.
- `Checkout::mutate(&self, args, input, code, status) -> Value` is `call` with `--request-id <new_request()>` appended. `Checkout::mutate_as(&self, request: &str, args, input, code, status) -> Value` appends the given request ID, for a step that sends the same request again (J5.3).
- `Checkout::confirmed(&self, args, input) -> Value` runs `args` with `--prepare` (`ok`, exit 0), then with `--request-id <new> --confirm <data.confirmation_id>` (`ok`, exit 0), and returns the confirm's answer. `Checkout::prepared(&self, args, input) -> Value` runs only the prepare, for a step that confirms by hand.
- `Checkout::repo(&self) -> &str` is the root as a string, for `--repo`.
- `new_id() -> String` (`ItemId::generate()`) and `new_request() -> String` (`RequestId::new()`) (R-7).
- `Checkout::onboard_fresh(&self, server) -> Value`, for a checkout whose main has no Manyhands configuration (R-12): `key import` of `server.client_key_path()` and `key select` (R-4); `repo enable` with `primary_branch` `main` and an identity, confirmed; `repo inspect` (`data.identity_state` `available`); `remote select` `origin` (`ok`); `host observe` (`presented_fingerprint` is `server.host_identity().sha256`, `pinned_fingerprint` null), then `host approve` confirmed with its values (R-5); `poll once`, whose main target (`refs/heads/main`) is `local_ahead` (the enable and the select each committed on main); `repo sync` (`effects.publication` `published`, and the server's main equals the checkout's: `repo sync` has no `data.publication`, `tests/cli_remote/collaboration.rs:768-771`, `tests/cli_remote/journeys_c5.rs:678`). Returns the poll's answer.
- `Checkout::onboard_clone(&self, server) -> Value`, for a checkout whose main already holds a configuration that selects `origin`: `key import` and `key select`; `repo enable` with an identity, confirmed; `repo inspect` (`data.identity_state` `required`); `repo identity-set` with the same identity, confirmed; `remote select` `origin` (`already_applied`); `host observe` and `host approve` as above; `poll once`, whose main target is `current`. No `repo sync`. Returns the poll's answer.
- `Remote<'a>(&'a SshRemoteFixture)` reads the bare repository by path (R-9): `branch(name) -> Option<git2::Oid>`, `file(branch, path) -> Option<String>`.

## Coverage

Each of the owner's flows and edge cases (Wave decision 2), the step that covers it, and the assertion that fails without the behaviour. The review-ready comment reproduces this table with each row's result.

| Flow or edge case | Step | Fails without the behaviour because |
| --- | --- | --- |
| Initialize a repository (existing) | J1.1 (`onboard_fresh`) | `repo enable` must answer `ok` and `repo inspect` show `registered` and `identity_state` `available` |
| Initialize a repository (new) | J2.2 | `repo create` must answer `ok`, and the later close must publish from it |
| Add a key | J1.1 | `key import` must answer `ok` with `data.id`, and the poll after it must authenticate with that key |
| Approve the remote | J1.1 | `host approve` must answer `ok`, and the poll after it must not answer `host_approval_required` |
| Create a ticket | J1.2 | `data.slug` present; `ticket show` reads it |
| Update a ticket | J1.3 | `ticket show` must read the saved status and body |
| Add a comment | J1.4 | the server's ticket branch must hold the comment file |
| Create a document | J1.5 | `document show` must read its title and body |
| Update a document | J1.5 | `document show` must read the saved body |
| Close a ticket | J1.7 | the server's main must hold the ticket with `closed_at:`; the server's ticket branch, present at J1.4, must be gone |
| Promote a document | J1.8 | the server's main must hold the document with the saved body; the local branch and worktree must be gone |
| Repo inspect | J1.1, J1.9 | `registered`, `publication_remote`, `identity_state`, and an empty `operations` at the end |
| Ticket list | J1.6, J1.9 | the ticket in `--closure open`, then in `--closure closed` and not in `--closure open` |
| Existing repository; changed host key | J4.3; J5.3 | a configured clone must need and accept `identity-set`; a rotated host key must stop the close with `host_replacement_required` and leave the server's main unchanged; `host replace` and the same request must finish it |
| Offline, then published | J3 | the close and promote must answer `pending`; after `repo sync` the server's main must hold both |
| Collaborator clone | J4 | B's onboarding poll must bring in A's ticket and comment; A's poll must bring B's reply; B's retirement must remove its worktree |
| Refusals | J5.1, J5.2, J5.4 | the second save must answer `external_change` and change nothing; `--ready`/`--blocked` must respect the dependency; the protected key must answer `unlock_required` with nothing pushed |

## Part C: The Journeys (K-2 to K-6)

Each journey starts its own server with `SshRemoteFixture::start()?` and makes its own checkouts. Every step asserts the answer's `code` and exit status through the driver; every write goes through `mutate`, `mutate_as` or `confirmed` (F-8); the parenthesised fields are the further assertions that make the step's effect observable. Steps marked **(record)** are record steps (Conventions).

**Journey 1, `golden_path` (K-2).**

1. `Checkout::git(&server, "a")`, then `onboard_fresh`. Then `repo inspect` (`data.registered` true, `data.configuration.publication_remote` `origin`, `data.identity_state` `available`).
2. `ticket create` T with a new item ID, title, `type` `task`, `status` `open` (`data.slug` present, `effects.checkpoint` `committed`).
3. `ticket show` T (take `data.observation`), then `ticket save` with `status` `in_progress` and a new body; `ticket show` reads both.
4. `comment add` on T (`effects.publication` `published`); the server's branch `manyhands/ticket/<T>` now exists and holds `.manyhands/comments/<T>/<comment>.md`.
5. `document create` D at `docs/e2e/guide.md` with a title and body; `document show` reads them; `document save` of a new body; `document show` reads the new body.
6. `ticket list --closure open` holds T.
7. `ticket close` T confirmed (`data.publication` `published`, `data.cleanup` `complete`); the server's main holds `.manyhands/tickets/<T>/ticket.md` with a `closed_at:` line, and the server's `manyhands/ticket/<T>`, present at step 4, is gone.
8. `document promote` D confirmed (publication `published`); the server's main holds `docs/e2e/guide.md` with the saved body; the checkout has no `manyhands/document/<D>` branch and no `.manyhands/worktrees/<D>` (as `finished_once`). D's branch was never published, so the server is not checked for it (R-9).
9. `ticket list --closure closed` holds T and `ticket list --closure open` does not; `repo inspect` has an empty `data.operations`.

**Journey 2, `new_repository` (K-3).** The getting-started skill's order for a new repository whose remote comes later (its scenario D, then B, then step 6's "A remote with no `main` yet").

1. Start the server and delete the bare repository's `refs/heads/main` before any CLI call (R-13), so the remote is empty.
2. `Checkout::empty("new")`; `repo create` with `primary_branch` `main` and an identity, confirmed. `ticket create` T.
3. `key import` and `key select`; `remote add` `origin` with `server.url()`; `remote select` `origin` (`ok`); `host observe` and `host approve` confirmed.
4. `poll once` **(record)**: the skill expects `ok` with the main target `history_unknown`. No `repo sync`: the skill says not to run one against an empty remote.
5. The person's push (R-13): the test pushes the checkout's `refs/heads/main` to the bare repository by path with `git2`. The server's main now equals the checkout's.
6. `poll once` **(record)**: the skill expects `ok` with the main target `current`.
7. `ticket close` T confirmed (`data.publication` `published`); the server's main holds T with `closed_at:`.

**Journey 3, `offline` (K-4).**

1. `Checkout::git(&server, "a")`; `repo enable` with an identity and no `publication_remote`, confirmed; no key, no remote selected.
2. `ticket create` T, then `ticket close` T: its prepare has `details.publication` `pending_no_remote`; its confirm has `data.publication` `pending` and `data.publication_pending` `no_publication_remote`.
3. `document create` D, then `document promote` D confirmed (publication `pending`).
4. `key import`, `key select`, `remote select` `origin` (`ok`), `host observe`, `host approve` confirmed, `poll once` (main `local_ahead`), then `repo sync` (`effects.publication` `published`), as `tests/cli_remote/journeys_c5.rs:577-730`.
5. The server's main holds T with `closed_at:` and D at its path.

**Journey 4, `collaborator` (K-5).**

1. Checkout A: `Checkout::git(&server, "a")` and `onboard_fresh` (A's `repo sync` publishes main with its configuration).
2. A: `ticket create` T, then `comment add` C1 on T (`published`); the server has `manyhands/ticket/<T>`.
3. Checkout B: `Checkout::git(&server, "b")`, made after step 2, so its main holds A's configuration; `onboard_clone` (its `repo inspect` reads `identity_state` `required` and its `repo identity-set` answers `ok`: the existing-repository case; its `remote select` answers `already_applied`). B imports the same key file (R-4).
4. **(record)** B's onboarding poll (the answer `onboard_clone` returns) lists T's ref with disposition `materialized`. B's `ticket show` T reads its title; B's `comment list` T holds C1.
5. B: `comment add` C2 on T with `parent_id` C1 (`published`).
6. A: `poll once` (T's ref `fast_forwarded`); A's `comment list` T holds C2 at `depth` 1.
7. A: `ticket close` T confirmed (`data.publication` `published`).
8. B: `poll once` (T's ref `closed`; B's `.manyhands/worktrees/<T>` still exists); then `poll once --retire-completed` (`data.completion` `completed`; a `data.retirements[]` entry with `state` `retired`); B's `ticket show` T reads `closure.state` `closed` and `context.kind` `primary`, and B's worktree of T is gone.

**Journey 5, `refusals` (K-6).** On checkout A, `onboard_fresh`ed:

1. Stale save: `ticket create` X; `ticket show` X (observation O); `ticket save` X with O (`ok`); `ticket save` X with O again and another body: `external_change`, exit 3; X's local branch tip is the same before and after the refused save. Then `comment add` on X (`published`), so X's branch is on the server for step 4.
2. Dependencies: `ticket create` P; `ticket create` Q with `deps` `[P]`. `ticket list --ready` holds P and not Q; `ticket list --blocked` holds Q.
3. Changed host key, on P's close (as `tests/cli_remote/lifecycle.rs:1340-1365`): `prepared` P's close; `server.rotate_host_key()`; confirm it with request ID S (`mutate_as`): `host_replacement_required`, exit 3; P is still open (`ticket show` P `closure.state` `open`) and the server's main is unchanged. `host observe`: `presented_fingerprint` differs from `pinned_fingerprint`. `host replace` confirmed, its input the observed values plus `old_fingerprint` (the fingerprint pinned before the rotation). Then `ticket close --id <P> --request-id S` again, without `--confirm`: `ok`, `data.publication` `published`, `data.made_ready` holding Q (U-6). `ticket list --ready` holds Q.
4. Protected key, last: make a new Ed25519 key in the test, encrypt it with one bcrypt round and a passphrase the test keeps (R-8), write it and its public half into the journey's temporary directory, `key import` it with both paths and `key select` it. `poll once`: `unlock_required`, exit 3. Read the server's tip of X's branch; `comment add` on X **(record)**: the skill expects `partial`, `unlock_required`, exit 4, with the comment saved; the server's tip of X's branch is unchanged, and A's `comment list` X holds the new comment.

## Part D: Measurements (K-8)

After the five journeys pass, with no other cargo command running in the clone, every command inside one Devenv shell so that Devenv's start is not timed, and with `MANYHANDS_REQUIRE_SANDBOX=0` as the plan's other test commands:

1. Build the target untimed: `cargo test --all-features --locked --test e2e --no-run`.
2. `touch src/lib.rs` (its time only: no content changes, K-7), then time `cargo test --all-features --locked --test e2e`: the time from a library change to the result, build and run together.
3. Time the same command twice more, with nothing changed: the run alone. Record libtest's `finished in` too.
4. Time each journey by exact name once.
5. Time `cargo test --all-features --locked --test e2e -- --test-threads=1` once: what parallelism buys. Skipped under R-1's fallback, whose runner also prints no `finished in`: wall-clock times only.

The plan gives the exact command. Record the times, the commit, and the conditions (a factory sandbox; any other worker running, if known) in one ticket comment, and note two things for Cycle 02: `--all-features` makes `cargo test` link the desktop binary too, and a `touch` with no content change lets rustc's incremental cache reuse almost everything, so step 2 is a lower bound on a real library change. Bash's `time` keyword is used; `/usr/bin/time` is not installed on the owner's machine.

## Part E: The List (K-9)

AGENTS.md: in the fast-tier command, add `--test e2e` after `--test drafts` (line 56), keeping the code block's line breaks. Nothing else in AGENTS.md changes: Cycle 02 rewrites the section. Under R-1's fallback the target goes in the SSH tier instead, where the table's first row ("every SSH-harness target") covers it, and the fast-tier list is not changed.

## Testing

The target is the test. Every journey step asserts the CLI's `code` and exit status, and every publishing step also asserts what the server holds (R-9), so a regression in a flow fails its journey at that step with the call's whole output (Part B). The Coverage table names, for each flow and edge case, the assertion that fails without it.

Between steps an implementer runs only the journey it is writing, by exact name. At review-ready it runs the static gates and the whole `e2e` target, which is the CI tier. No other target is affected: nothing under `src/` or `tests/support/` changes (Cycle document K-7), so AGENTS.md's SSH-tier table selects nothing.

## Named Edits To Pre-Existing Tests

None. The Cycle adds `tests/e2e.rs` and files under `tests/e2e/`, and edits no existing file under `tests/` (Cycle document K-7). Proof: the plan's last task checks that `git diff --stat main...HEAD -- src tests/support Cargo.toml .github` is empty (save R-1's `[[test]]` entry).

## Document Amendments

- AGENTS.md: the fast-tier list gains `--test e2e` (Part E), unless R-1's fallback was taken. Cycle 02 rewrites the section and adds the target to the Build workflow.
- Wave 08 document: Cycle 01's boxes are ticked by the owner, or a session at the owner's request, after the close; the factory's closer changes no file.

## Rulings

R-1. **A libtest target, with the owner's fallback** (Cycle decision 7). The journeys run as ordinary `#[test]`s, in parallel, so the target needs no custom runner and Cycle 03's nextest runs it as it is. If any run of the target before review-ready shows the fixture failing under libtest for a reason F-5 explains (an EINTR, a hang at a pipe or wait, a Git transport error in the test process): the first journey alone at Task 1, the first parallel run of three journeys at Task 3, or the whole target at Task 6, the worker takes the fallback without asking: `Cargo.toml` gains `[[test]] name = "e2e"`, `harness = false`; `tests/e2e.rs` gets a `main` that calls `ssh_harness::initialize()` and `ssh_harness::run(&CASES)`, exactly as `tests/cli_remote.rs:103-126`; each journey becomes a `Case` named with Part A's exact test name, so the plan's `--exact` filters still select it; the runner prints `test <name> ... ok` and `N SSH cases passed` instead of libtest's `N passed`; the harness kills a case after 100 seconds (`tests/support/ssh_harness.rs:237`), and J1 and J5 make some 35 to 45 CLI calls each, so a kill there is the watchdog, not a stop step; Part D step 5 is skipped; and Part E puts the target in the SSH tier. Taken after AGENTS.md's line was committed, the line is reverted. The Task 1 comment records why, and the review-ready comment says so for Cycles 02 and 03. Cost if the libtest choice is wrong: Task 1 rework, and five serial journeys.

R-2. **Signal guard and Git home.** Each journey calls `crate::support::git_home::isolated()` first and runs its body inside `crate::ssh_harness::signals::run_case`, as the SSH harness runs each case (F-5, F-6). Cost if wrong: EINTR flakes in a CLI child's pipes or waits, or the developer's Git configuration in the test's own Git calls.

R-3. **No SSH in the test process.** Every SSH connection is the CLI's. The test uses `git2` only locally, by path: to clone the bare repository, to delete its main branch (J2.1), to push the first main branch (J2.5), and to read it (R-9). So `ssh_harness::initialize()` is not needed. A clone by path copies the server's branches as `refs/remotes/origin/*`, as a person's `git clone` over SSH does. Cost if wrong: an in-process SSH clone would need libgit2's transport set up before threads (F-5), which a libtest target cannot do.

R-4. **One key file per server.** The server allows one client key (`client_key_path()`, F-3). Every checkout of a journey imports that file by `private_key_path`, as `tests/support/cli_pair.rs:164-195` does, into its own data directory.

R-5. **Host trust as a person sees it.** `host approve`'s input comes from `host observe`'s `presented_*` values (as `tests/cli_remote/journeys.rs:154-187`), checked against `server.host_identity().sha256`, rather than built from the fixture.

R-6. **No golden files.** The journeys assert fields, not whole outputs: the contract tests already pin the bytes, and AGENTS.md allows one golden fixture per output format.

R-7. **IDs in-process.** Item, comment and request IDs are minted in the test (F-7), as the existing CLI tests do, not with `id new`. Every mutation carries a request ID (F-8; Part B's `mutate`).

R-8. **The protected key** is a new Ed25519 key made in the test (`ssh_key::PrivateKey::random`), encrypted with `ssh_key::Cipher::Aes256Ctr` and `ssh_key::Kdf::Bcrypt { salt, rounds: 1 }` as `tests/remote_polling.rs:465-483`, so the test stays fast, written with its public half (`PublicKey::to_openssh`) and imported with both paths. Being new, it cannot collide with the client key already imported, and the CLI cannot unlock it, so it never reaches the server. The passphrase is a constant of the test and is never given to the CLI.

R-9. **What the server holds**, read from the bare repository by path with `git2`: a branch's tip, and a file's text at a branch's tip. A closed ticket: its `ticket.md` on the server's main holds a `closed_at:` line. A promoted document: its path and body on the server's main. A deleted branch: present before the step, absent after. A branch the journey never published is not checked on the server.

R-10. **When the CLI answers otherwise** (Cycle decision 8). At a stop step the implementer changes no product code and does not loosen the assertion: it comments with the step, the command, its input and the whole answer, sets `waiting`, and stops. At a record step it asserts the answer the CLI gives (its code, exit status and the fields the step names), provided the journey's later steps still pass and nothing is lost (no unfinished operation left that blocks a later step, no write missing), and records the difference in its next comment for Cycle 02's skill rewrite; if the later steps cannot pass, the record step becomes a stop. One correction needs no stop: a field path or flag spelled differently from the one the step's cited existing test (F-9) asserts is corrected to the cited test's, and noted in the next comment.

R-11. **Names and layout** are Part A's; the plan's commands use them.

R-12. **Onboarding order.** Key, then `repo enable`, then `repo identity-set` for a configured clone, then `remote select`, then host trust, then the first poll: the getting-started and repositories skills' order. A fresh checkout's poll reads main `local_ahead` and is followed by `repo sync`; a configured clone's reads it `current` and is not. No step branches on what it observes.

R-13. **The empty remote and the person's push.** J2.1 deletes the bare repository's `refs/heads/main` before any CLI call, and J2.5 pushes the checkout's main to it by path with `git2` (`Repository::remote_anonymous(<bare path>)`, then `push(&["refs/heads/main:refs/heads/main"], None)`). This stands for the person's own `git push` that the skills ask for (Wave decision 9). When vh-km5zg lands, the push goes.

R-14. **Platforms.** No `cfg` gate in the target. `run_case`, `git_home` and `cli_command` each have a non-Unix path (`ssh_signals.rs:34-45`; `git_home.rs`; `cli.rs:80`), and the reviewer checks by reading that the target uses nothing Unix-only. Every checkout's home holds `core.autocrlf = false`. Paths reach the CLI as UTF-8 strings. The journeys first run on macOS and Windows in Cycle 02.

R-15. **The record.** The factory implements this Cycle, so its record is the ticket's comments (the working-on-a-ticket skill's factory mode): the start comment, one after each task, the measurements and the review-ready evidence. No separate ledger file.

## Unverified

Each is checked at the step named; R-10 says what a different answer means.

- U-1. That the server runs under libtest's threads with R-2's guard: alone at Task 1, in parallel with other journeys at Task 3 and Task 6 (R-1's fallback if not).
- U-2. The empty remote's first poll reporting main `history_unknown` (J2.4, record).
- U-3. The poll after the person's push reading main `current` (J2.6, record).
- U-4. B's onboarding poll materializing a ticket that exists only on A's published branch (J4.4, record).
- U-5. `comment add` with the protected key answering `partial`, `unlock_required`, exit 4, the comment saved (J5.4, record).
- U-6. `made_ready` naming Q, a ticket that exists only on its own branch (J5.3; the existing test's dependent is on main, `tests/cli_remote/journeys_c5.rs:748-754`; a stop step, since the tickets skill states `made_ready`).
- U-7. Selecting the protected key fences the repository (`src/repository/keys/registry.rs:515-517`); since vh-hyksw a credentials fence forgets nothing (`src/repository/remote/state.rs:2709`), so X's next publication should still be accepted, while `tests/support/cli_pair.rs:20-23` still describes an older `history_unknown`. If J5.4's `comment add` answers `recovery_required` instead, that is a stop, and the comment names this.
- U-8. The run time (K-8).

## Alternatives Rejected

- **A container remote** (testcontainers): Wave decision 3.
- **The SSH harness** (`harness = false`, serial child processes): a custom runner, no parallelism and no nextest today; kept only as R-1's fallback.
- **New cases in `cli_remote`**: that target is serial under the SSH harness and belongs to the regression suite, not the CI tier.
- **`CliPair`** (`tests/support/cli_pair.rs`): it clones over SSH in the test process (`:148-152`), which needs R-3's initialization, and it needs `cli_remote.rs`'s crate-root helpers.
- **One journey for everything**: a failure early would hide every later flow, and one journey cannot run in parallel.
- **The fixture's client key, encrypted, as the protected key**: it works (importing a copy at a new path is not refused), but a new key cannot collide with the first import.

## Risks

- **A journey finds a product defect.** That is the suite's purpose, but a factory worker then waits on the owner at a stop step (R-10). The Unverified list names where it is most likely.
- **The server's Git helpers inherit the test process's environment** (F-3): on the owner's machine and in every implementer's local run, the developer's `HOME` and Git configuration reach `git upload-pack` and `git receive-pack`. The SSH targets isolate them in their child processes; this target does not, and changing the fixture is outside this Cycle (K-7). A failure that only one machine shows points here first. Recorded for Cycle 02 (the Cycle document's notes).
- **Load.** Five journeys, each with a two-thread server and one CLI child at a time, run in parallel; the CLI's 30-second limit per call (F-2) bounds a hang.
