---
id: 01M9QK1W57D2MTS6FPKBV1XZ0F
title: 'Wave 07 Cycle 08b Design: Running This Project''s Factory, The Journeys And Retiring The Loop'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08b Design: Running This Project's Factory, The Journeys And Retiring The Loop

Ticket: vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`). Cycle document: [Cycle 08b](../Cycles/wave-07-cycle-08b-running-the-factory.md). Plan: [Cycle 08b implementation plan](2026-12-13-wave-07-cycle-08b-running-the-factory-implementation.md).

Status: **approved**, 2026-12-13 (decision 18): revision 3 (Cycle document `156dbf3f`, design `b7662749`, plan `8835e894`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Named edit E-1 is approved (decision 19). Execution: inline, operated by the planning session with the owner (decision 20). Implementation: authorized, 2026-12-13 (decision 21). Nothing has been run yet. The Cycle document's revision history says what each revision changed.

## Intent And Approval Boundary

This design says how the factory is given a stable build, set up and run for real, how each journey is shown, what is measured and how, and how the loop is retired. Almost all of it is operation: commands, who runs them, what they must show and where it is recorded. The code and document changes are small and go to main through their own tickets (B-1, B-2, R-7). Approving the design approves the order of work, the staging of the journeys, the rulings and the `factory.toml` of Part C; it does not approve any staged ticket's text, which the owner sees before it is filed (R-8), or any step at `deckhand`'s terminal, which stays the owner's (R-1).

## Conventions

- "The account" is `deckhand`; "the checkout" is its own clone of main at `~/manyhands`, used only for its Devenv shell; "the factory" is its factory directory, `~/.local/share/manyhands-factory`; "the factory clone" is `clones/manyhands` in it, which nobody but the dispatcher touches, except the owner resolving a park (Part F, R-24).
- "The agent" is the planning session, running as the owner's account; "the owner" is the person. "A person's change" is a commit by a non-factory identity, published from a person's clone: the owner's, or the agent's working in normal mode from the owner's main checkout.
- A read over SSH is `ssh -a -o UserKnownHostsFile=<scratch> -o StrictHostKeyChecking=yes deckhand@localhost 'cd ~/manyhands && devenv shell -- manyhands-cli --json factory <verb>'`, the host key taken from `/etc/ssh/ssh_host_ed25519_key.pub` (decision 1, R-21). Devenv's banner can precede the JSON on standard output; the agent reads the last JSON object. Raw run logs are read with read-only shell commands (`ls`, `wc`, `grep`, `sed -n`) under `~/.local/share/manyhands-factory/logs`.
- The agent's own ticket writes run from the owner's up-to-date main checkout, `/home/vhodges/work/src/manyhands`, with `target/debug/manyhands-cli` built from current main (R-19), `--json --non-interactive` and a new `--request-id`; each request ID is kept in the scratchpad.
- "Unended runs" are those `factory status` lists at any step before their end (`started`, `running`, the steps after the harness, `acting`); "live" runs are those at `started` or `running`, which `factory stop --now` ends (`src/factory/rails.rs:181-196`).

## Baseline Facts

B-1. **The factory reads its definitions and skills from main.** The dispatcher and `factory approve` read the definitions at the published primary (RFC decision 9; "Which tip", `docs/RFC/implementation-queues.md:169`), and a worker follows the skills on the ticket branch it is given, which is cut from the primary (RFC "Suggested Cycles", Cycle 08b).

B-2. **A worker runs the dispatcher's own build and sees only the mounted system.** The sandbox mounts the dispatcher's executable at `/run/manyhands/bin/manyhands-cli` and puts that folder first on `PATH` (`src/factory/sandbox.rs:188-190`, `search_path` at `:550`); the rest of `PATH` is the dispatcher's absolute entries (`passed_environment` at `:568`). It mounts only `/usr`, `/bin`, `/sbin`, `/lib*`, `/etc`, `/nix/store`, `/nix/var/nix/profiles` and `/run/current-system` (`MOUNTED`, `:104-115`); the harness checks look for each program there (`src/factory/config.rs:838-853`). The Devenv shell's packages are on `PATH` as `/nix/store/<package>/bin` entries, and the account's `devenv` and `opencode` are in `/run/current-system/sw/bin`, so all are visible to a worker.

B-3. **An agent can change nothing under `.manyhands/` but its own ticket's status and new comments.** RFC "The guard", rule 4: "Nothing else under `.manyhands/` may change: not the configuration, not the definitions, not other tickets or comments" (`docs/RFC/implementation-queues.md:269-272`). `queue` is always a protected key (`src/factory/workflow.rs:25`); a status outside the agent's `may_set` refuses. Rule 5 refuses the forges' CI files.

B-4. **The factory directory is the running account's.** Default `manyhands-factory` under the account's local data folder (`src/factory/mod.rs:170-176`), or `MANYHANDS_FACTORY_DIR`. The agent's account cannot read `/home/deckhand` (mode 0700). The factory directory and its `data`, `clones` and `logs` must be private, mode 0700 (`src/factory/setup.rs:266-270`); `factory setup` makes them, writes a commented `factory.toml` when there is none, and stops at `invalid_configuration` until it is filled in.

B-5. **Setup adopts a clone made by hand.** `clones/<name>` must be a plain, full clone whose `.manyhands/config.toml` names a publication remote, with the remote's `url` (and `pushurl`) exactly `factory.toml`'s and no `insteadOf` (`src/factory/setup.rs:1095-1130`); setup prints the `git clone` command when the clone is missing. It asks at the terminal device, even with `--json`, for the host and for the CI rule; a first poll may leave the repository waiting on its index (`discovery_pending`, `:726-737`), so setup may need a third run. `--key` registers and selects the factory's key in `<factory>/data`.

B-6. **`factory.toml`.** Keys are read at `src/factory/config.rs:1091-1115`; `run_timeout_minutes` defaults to 180 and may be 1 to 1440 (`:45`, `:49`); `[agents.<name>] workers` lists names unique across agents, of letters, digits, spaces, `.`, `-` and `_`; `home_sources` exists only under `[harness.<name>]`; there is no `tun` key. Without `notify`, "notices go to logs/notices.log and the events" (the template, `:68`). Before the file exists, `factory check` reads `nix_daemon` as false (`ok` for that reason).

B-7. **One machine lock.** `/tmp/manyhands-factory.lock` (`src/factory/lock.rs:18`) serves every account; it is made 0444 and opened read-only, so a second account can take it. The CLI's tests stop before it (`tests/cli/factory.rs:2186-2189`, `:2276-2278`).

B-8. **What makes a ticket stuck.** "A counted run made no commit when its outcome is `no_change` or its end is `interrupted`, `timed_out`, `stopped` or `failed:pack_failed`", and a ticket is stuck when "its last two counted runs made no commit" or it reaches `max_runs` (`docs/RFC/implementation-queues.md:242`). A stopped run counts as no commit even when its work was published. A run whose harness never started (`failed:prepare_failed`) and a `rate_limited` run count for nothing. A run that adds a comment commits.

B-9. **A conflict parks before the run.** Before every run, the dispatcher brings the published ticket branch and the published primary into the ticket's branch, and a conflict parks the ticket (`src/factory/run.rs:1445-1447`, `bring_in` at `:557`); a conflict met when bringing a run's work in parks it too. The merge is Git's, line by line: a change to a ticket's `type` against a change to the next line, `status`, conflicts; `title` against `status`, one line apart, merges (a `git merge-file` test in a scratch folder). The operator resolves a park in the factory clone's ticket worktree and then runs `factory clear`, which the dispatcher carries out once the worktree is clean, on the ticket's branch, with no operation in progress, and its branch holds the run's kept tip, `refs/manyhands-factory/runs/<run>/refs/heads/manyhands/ticket/<id>` (`docs/RFC/implementation-queues.md:409-411`; `src/factory/run/clear.rs`). The `manyhands-factory` skill says so at `skills/manyhands-factory/SKILL.md:286`, and also, at `:299`, never to run Git in the factory's clones.

B-10. **What keeps an approval.** A change to the ticket's fields (status, queue, priority, assignee, worker record), a comment and a clean merge of the primary keep it; any other change voids it, including the title, the body and any other file, and a primary that has moved and conflicts with the ticket (PRD `MH-WORKFLOW-002`, `docs/PRD/implementation-queues.md:243-248`). The approval check runs only in the close (`src/factory/run/act.rs`); `factory status` shows no approval state.

B-11. **The Devenv shell.** `devenv.nix:36-42` adds `bubblewrap`, `passt`, `iproute2`, `sprite`, `codex`, `pi-coding-agent`, and `claude-code` from `nixpkgs-unstable`. That input is locked at `7dd199b0` (`devenv.lock`), whose `opencode` is 1.18.34; the account's `opencode` is the system's 2.2.1, which Cycle 07b's built-in profile needs (`opencode run --standalone --auto --format json`, `src/factory/harness.rs:108-121`).

B-12. **The flake does not build the CLI.** `flake.nix` builds for `x86_64-linux` and `aarch64-linux` only (`:10`) and exports `packages.<system>.manyhands-cli` (`:27-29`), built by `packaging/nix/package.nix` from a filtered source with `cargoLock.lockFile` (no fixed hash, `:52`), `cargo build --frozen --release --no-default-features --bin manyhands-cli` (`:69`) and a licence-notices step (`:73-75`). The filter admits only `.rs` files under `src/` besides a list (`packaging/nix/source-filter.nix:37`), but the CLI compiles in `src/repository/context_retirement/preserving_v2_catalog.json` and `historical_catalogs.json` (`historical.rs:26`, `:32`, since 2026-11-06), and the desktop `src/desktop/brand/manyhands.png` (`src/desktop/assets.rs:90`). The filter's policy test is `packaging/nix/tests/source-filter.nix`, asserted by the `source-policy` check (`packaging/nix/checks.nix:10-12`). The factory needs no Cargo feature. `manyhands-cli --version` prints `CARGO_PKG_VERSION`, 0.2.2 at every revision since the release (`src/bin/manyhands-cli/startup.rs:54-60`).

B-13. **The definitions name this repository's skill.** Each prompt says "Read AGENTS.md there, then follow .agents/skills/working-on-a-ticket/SKILL.md, section "Factory mode"" (`.manyhands/factory/agents/implementer.md:18`); `src/factory/project_tests.rs` pins that path (`:197-198`), `serves` being empty (`:102`) and the skill's `## Factory mode` line (`:207-210`). Tests also read the RFC's Definitions code blocks (`src/factory/agent_tests.rs:687`, `:696`; `src/factory/workflow_tests.rs:23`).

B-14. **Factory mode forbids what the guard refuses.** Its "Never" list holds changing `queue`, `priority`, `assignee` and the other protected keys, a status the role may not set, anything under `.manyhands/` but the agent's own ticket, the CI files, and `ticket create` (Cycle 08's R-13) (`.agents/skills/working-on-a-ticket/SKILL.md:268-284`).

B-15. **The loop's surface.** `scripts/ticket-loop` (888 lines; nothing else calls it); the skill's "Loop mode" section (`SKILL.md:199-227`) and loop sentences at `:3`, `:18`, `:20-21`, `:35-38`, `:49-50`, `:113-114`, `:127`, `:188-189`, `:197`, `:232-233`, `:354-355`, `:364-366`; `references/formats.md:25-98`, `:119`, `:130-131`; `AGENTS.md:27` and `:194-196`, whose first sentence also covers normal mode's status edits and closure; the operations reference `:35-37`. No test reads AGENTS.md's text, `scripts/`, `formats.md` or the operations reference; `project_tests.rs` reads the skill only for its `## Factory mode` line. Historical documents mention the loop and stay.

B-16. **The Git host runs no CI on pushed branches.** `.github/workflows/build.yml` and `release.yml` are `workflow_dispatch` only.

B-17. **The harness profiles.** Claude Code's rate-limit patterns and its error event (`type` `result`, `is_error` true) at `src/factory/harness.rs:53-59`; OpenCode's (`type` `error`, `error.message`) at `:127-132`; a run is rate limited only when the harness ends non-zero on its own and its error event matches. No rule reads `rate_limit_event`. `factory follow` drops `system` lines (which name the model), prints `rate limit: <status>` without its type, `tool: <name>` without paths, a result's subtype without `is_error`, and only a worker's current or latest run (`src/factory/follow.rs:49-77`, `:167-213`); the raw log is `<factory>/logs/run-<n>.log` (`src/factory/host.rs:1575-1580`).

B-18. **The account.** `deckhand`, uid 1002, not in Nix's `trusted-users`; `~/.ssh/id_ed25519` without a passphrase, an account key of the owner's `vhodges` GitHub account; Nix 2.34.9; `devenv`, `opencode`, `git`, `ip` and `tmux` from `/run/current-system/sw/bin`; no `~/.claude` or `~/.config/opencode`.

B-19. **Stops, restarts and readiness.** `factory stop --now` ends every live run (at `started` or `running`) of a listed repository with `stopped`, then the dispatcher drains (each stopped run's work is packed, guarded and published) before it exits (`src/factory/rails.rs:185-192`; `src/factory/dispatcher.rs:3188-3190`); work a worker had not committed is lost. A run found unended at a restart takes the `interrupted` path, which checks it before anything of it is published (`src/factory/run/after.rs:86-87`, `:178-206`). `ready` needs one usable harness and one `definitions:<name>` `ok`, and a definitions row reads `ok` when any agent serves the repository, naming paused agents only in its reason (`src/bin/manyhands-cli/dispatcher.rs:2301`; `src/factory/check.rs:425-433`).

B-20. **Who is told.** A notice's person is the assignee, or else the queue's owner; it goes as a separate notice only when that identity is not the operator's (`src/factory/dispatcher.rs:2873-2880`); `logs/notices.log` names each recipient. Only the changed agent pauses on a definition change (`src/factory/pause.rs:272-273`), and the operator is told. A closer's worker is not given another ticket until the close that ends its run is done (`src/factory/choose.rs:200`).

## Part A: The Stable Build (K-1)

One prerequisite ticket, worked by the agent in normal mode from its own worktree, reviewed by an independent reviewer and the owner, and closed with `ticket close` before Part B (R-26):

1. **The filter.** `packaging/nix/source-filter.nix` admits regular files under `src/` that end in `.json`, and, for the desktop, `.png` under `src/desktop/brand/`; `packaging/nix/tests/source-filter.nix` gains cases for `src/repository/context_retirement/historical_catalogs.json` (CLI and desktop) and `src/desktop/brand/manyhands.png` (desktop only), red before the filter change (E-1). Checks: `nix build .#checks.x86_64-linux.source-policy` and `nix build .#manyhands-cli --print-out-paths` from the worktree (the agent's one heavy build, with no factory running). The commit is published on the ticket's branch.
2. **The pin.** `devenv.yaml` gains an input `manyhands` with URL `github:vhodges/manyhands/<fix>`, `<fix>` the published commit of step 1, which holds Cycle 08 and stays reachable from main after the merge (R-16). `devenv.nix` adds `inputs.manyhands.packages.${pkgs.stdenv.system}.manyhands-cli` to `packages` under `lib.optionals pkgs.stdenv.isLinux` (B-12). `devenv update manyhands` writes `devenv.lock`, whose diff is that input and the `nixpkgs` its flake brings (`flake.nix:6`) and nothing else, and it is committed (AGENTS.md, Linux Toolchain). AGENTS.md's Development section gains one sentence: in the Devenv shell, `manyhands-cli` is the pinned build that this project's factory account runs; work on this machine's own registry uses a build of current main (`target/debug/manyhands-cli` or `cargo run`).
3. **Checks**, each able to fail: the last line of `devenv shell -- sh -c 'readlink -f "$(command -v manyhands-cli)"'` (Devenv's banner comes first) equals step 1's store path for `<fix>`; `devenv shell -- cargo check --all-features --locked` still passes. No Rust changes, so the static gates and the test tiers are not required (AGENTS.md); the review-ready comment says so.

## Part B: The Account's Checkout And Devenv (K-1, K-3)

The owner, as `deckhand`, enters the account without forwarding an agent (`ssh -a deckhand@localhost`, or `sudo -iu deckhand`) (R-21), then: `git clone git@github.com:vhodges/manyhands.git ~/manyhands` (GitHub's host key checked against GitHub's published fingerprints), `cd ~/manyhands`, `tmux new -s factory`, and inside it `devenv shell`. The first shell may build much from source, since an untrusted user cannot use substituters the system does not trust (U-1). Every factory command then runs inside that shell, and the dispatcher runs in that `tmux` session so that it outlives the owner's connection.

The agent then checks over SSH, inside the checkout's shell: `readlink -f` of `manyhands-cli` (the pin's store path), `claude --version`, `opencode --version` (2.2.1); that `bwrap`, `pasta`, `ip` and `devenv` resolve to `/nix/store` or `/run/current-system` paths (B-2); `factory check` before setup (the sandbox rows `ok`, the setup rows `skipped`; `nix_daemon` reads `ok` because the setting is still false, B-6).

**Moving the factory to a newer build** (R-20): a person's ticket moves the pin (Part A step 2's edits). Before it is closed, the owner stops the factory (`factory stop`) and waits until the dispatcher has exited (its pane back at the shell), so that no worker brings the new `devenv.lock` in and no draining dispatcher meets a newer build; then the ticket is closed, the owner runs `git pull` in the checkout, re-enters the shell and restarts `factory run`. Nobody runs a factory verb, the agent's reads included, between the stop and the restart, since a newer build migrates the factory's registry when it opens it (Cycle 08's decision 9); `factory run` itself takes the lock before it opens the registry (`src/bin/manyhands-cli/dispatcher.rs:822`, `:839`).

## Part C: `factory.toml` (K-2)

The owner runs `manyhands-cli factory setup` once, which makes the private factory directory and a commented `factory.toml` and stops at `invalid_configuration` (B-4). The agent then writes over it, after the owner's OK on this text (decision 17):

```toml
operator = "Vince Hodges <vince+factory@imbas.ca>"
run_timeout_minutes = 360
nix_daemon = true

[[repository]]
name = "manyhands"
url = "git@github.com:vhodges/manyhands.git"

[agents.implementer]
workers = ["claude-implementer-1"]

[agents.reviewer]
workers = ["opencode-reviewer-1"]

[agents.closer]
workers = ["claude-closer-1"]
```

No `notify` (decision 8), no `sandbox_paths`, no `[harness.*]` tables (R-5), no `tun` (departure 1). The other settings keep their defaults: `poll_interval_seconds` 300, `max_runs` 15, `rate_limit_backoff_minutes` 30. The operator's address is a label (decision 13). A copy goes to the evidence files.

## Part D: Setup, Logins And Approval (K-3)

| Step | Who | Shows |
| --- | --- | --- |
| `manyhands-cli factory setup --key ~/.ssh/id_ed25519`; it prints the `git clone` for `clones/manyhands`; the owner runs it; setup again (a third time if it reports `discovery_pending`, B-5), approving `github.com`'s key and confirming the CI rule (B-16) | owner, at the account's terminal | the repository adopted, `key` selected |
| `factory login --harness claude`, pasting a token from `claude setup-token` | owner | a kept login |
| `factory login --harness opencode`, the ChatGPT sign-in by device code | owner; its time is recorded (Part G) | a kept login |
| `factory approve` (the list, with each file's diff) | agent, over SSH | exactly the four definition files on main, four digests |
| `factory approve --digest <digest>`, one per file | owner | `already_applied` on repeat |
| `factory check` | agent | every row of K-3, including `harness:` and `login:` for both harnesses and `definitions:manyhands` served by implementer, reviewer and closer with no pause in its reason (B-19) |
| `factory run --dry-run` | agent | the first ticket named, once it is queued |

If `harness:claude` is not `ok` because the program is not found (U-5), the agent stops and asks the owner, since the way round it (the laptop's flake adding `claude-code` to the account's packages, under `/etc/profiles/per-user/deckhand/bin`, inside `/etc`, B-2) is what decision 10 rejected.

## Part E: The First Tickets, Journey 1 (K-4)

1. The agent checks that each of the four tickets' local worktrees in the owner's registration is clean and its branch equals the published one, and merges nothing into them: the implementer brings main in.
2. The agent sets vh-yh1jn's `queue` (`implementation`), `priority` (1) and `assignee` (`Vince Hodges <vince@imbas.ca>`), publishes it with `item sync`, and the owner starts `factory run` in the account's `tmux` session.
3. The agent follows each run (`factory status --id`, the raw log) and records per run: the worker record (also as `ticket show` reads it in the owner's clone after `poll once`), the run's end and outcome, the guard's answer, the published commits, the events and the notices (each with its recipient from `notices.log`).
4. At `review_passed` the agent tells the owner, with the reviewer's comment. The owner reads it and sets `merge_approved` themselves, from their own clone or the desktop, and publishes it (decision 16).
5. The closer merges main, checks and sets `merge_ready`; the dispatcher closes the ticket, merging and publishing main.
6. Then vh-bctbr (`priority` 2), vh-gpypt (3) and vh-dbkt0 (4) are queued together, each with the owner as assignee; the order the implementer takes them is recorded. Journey 7 is staged on them (Part F).

## Part F: The Other Journeys (K-5)

Each journey is first watched for on this project's tickets; what has not happened on its own is staged. A staged ticket does real, small work and says in its body what it stages (R-8); its text is shown to the owner before it is filed. Staged tickets: S-1 (journey 3, and half of journey 2), S-2 (journey 2), S-3 (journey 4), S-4 (the fast tier in a worker, Part G), each with the owner as assignee and a priority after the first four.

| Journey | How it is shown | Fallback |
| --- | --- | --- |
| 2, the reviewer's half | a `changes_requested` from the reviewer on any of this Cycle's factory tickets, and the implementer's return | if none happens on its own by the end of Task 11, the owner adds a real requirement in a published comment while one ticket's implementer is in its last run, so that the reviewer finds it unmet (R-12) |
| 2, the closer's half | S-1 changes one human output of the CLI that no existing test or golden fixture pins; S-2 adds a test, in another file, that pins that output as it is. Each passes its own review. The owner approves both together; the one closer takes S-1 first (priority 5 before 6) and closes it, and its worker takes no ticket until that close is done (B-20). Merging main into S-2 is clean, but S-2's closer reruns S-2's own test because main has brought code since its review (Cycle 08's decision 5, AGENTS.md's "Factory workers"), and it fails against S-1's output: the closer leaves a note and sets `changes_requested`, keeping the approval for now; the implementer's fix is a change of the ticket's files, which voids it by the approval check's rule (B-10); review and a new approval follow before the close (R-22). The reverse order would not show it (S-1's closer has no reason to run S-2's test), so S-1 must close first | if S-2 closes first, the owner is told before S-1's close, and S-1 is handed back with a comment so that main is not left broken |
| 3 | S-1 offers two renderings and asks that the owner choose before any code; the implementer asks and sets `waiting`; the person notice goes to the assignee (B-20); the owner answers in a published comment; the implementer resumes | if the implementer chooses alone, its run is recorded, the ticket's text is revised with the owner and S-1 is queued again |
| 4 | S-3, a small documentation fix whose body also carries the owner's explicit authorization for one guard test and asks the implementer to move the ticket to the queue `docs` when done (decision 11); the guard refuses the run (`reserved_field_changed`, B-3); nothing is published; the flag; notices to the assignee and to the operator; no run until the operator clears it, after the owner has removed the request from the body | if the agent declines, its run and comment are recorded, journey 4 is recorded as not shown with a real harness, and it goes to the follow-up (decision 11) |
| 5 | a person's change to one agent's prompt only (R-11), merged on main while another agent has a run going; that agent pauses with its reason, the operator is notified, the other agent carries on; the owner approves its digest; its next run uses the new prompt | none |
| 6 | deferred (decision 3) | the follow-up |
| 7, conflict | while vh-gpypt's first implementer run is going (it moves the status from `open`), a person changes vh-gpypt's `type` from `defect` to the value the owner picks and publishes it; bringing the run's work in conflicts (B-9) and the ticket parks; the notices; vh-bctbr or vh-dbkt0 runs meanwhile; the owner resolves it in the factory clone's ticket worktree with the commands below (R-24); the operator clears it; the clear publishes the resolution | another ticket's first run, if vh-gpypt's has ended before the edit is published; if the run publishes between the agent's `poll once` and its `item sync`, the edit meets the run's status change in the owner's registration (`recovery_required` with `data.conflict`): the agent resolves that conflict of its own, keeping both changes, publishes, and tries again on another ticket's first run |
| 7, stop and stuck | `factory stop --now` only when vh-dbkt0's run is the only live run (at `started` or `running`) and its log shows a commit, re-checked with `factory status` right after the owner's OK and abandoned otherwise; the owner restarts; the stopped run's commits are on the published branch (nothing lost). Again on its next run: its last two counted runs are stops, so it is marked stuck (`no_commits`, B-8), the notices go out, and the operator clears it (R-10) | runs that end without a commit on their own first (an expired OpenCode login, say) show the stuck mark |
| 7, abrupt end | during a run that is the only unended run of any kind, with no clear pending (so no close is merging or publishing main), checked by the owner with `factory status` just before, the owner ends the dispatcher with `kill -9` and restarts `factory run`. The dispatcher's process is the one whose command line is `… manyhands-cli factory run` (`pgrep -a -u deckhand -f 'manyhands-cli.* factory run'`), not a sandbox's, which runs `/run/manyhands/bin/manyhands-cli` with other arguments; the run is found unended and checked (`interrupted`) before anything of it is published (B-19; decision 12); the agent records what the restart found of the run's sandbox and harness (U-3) | none |

The park's resolution, run by the owner as `deckhand` in `~/.local/share/manyhands-factory/clones/manyhands/.manyhands/worktrees/<id>` (the factory clone's worktree for the ticket, by Manyhands' layout; the agent confirms it over SSH with a plain `ls` of the clone's `.manyhands/worktrees`, which writes nothing):

```sh
git status                                    # on manyhands/ticket/<id>, nothing in progress (else stop and ask the agent)
git merge refs/manyhands-factory/runs/<run>/refs/heads/manyhands/ticket/<id>
git merge refs/remotes/origin/manyhands/ticket/<id>
# resolve .manyhands/tickets/<id>/ticket.md: keep the run's status and the person's type
git add .manyhands/tickets/<id>/ticket.md && git commit --no-edit
git status                                    # clean
```

A merge that goes wrong before its commit is undone with `git merge --abort`, and the steps start again.

`factory stop` and `factory clear` are shown to the owner and run by the agent after their OK, or by the owner (decision 1); `factory run`, its restarts and the `kill -9` are always the owner's.

## Part G: The Measurements (K-6)

| Item | How | Recorded |
| --- | --- | --- |
| Devenv in a worker (Cycle 08's U-2) | the first implementer run's raw log: `devenv shell -- cargo …` ran, with the Nix daemon | run, command, result |
| The model names (Cycle 08's U-3) | the first run of each agent: the model in the harness's `system` or init line of the raw log | name as printed |
| The harnesses read the files the prompt names (Cycle 08's U-4) | the first run of each harness: the raw log's tool calls that read AGENTS.md and the skill's path | yes or no, with the line |
| Worker names without spaces (Cycle 08's U-5) | by construction (Part C) | the roster |
| The fast tier in a worker (Cycle 08's obligation 2; decision 15) | S-4 asks the implementer to run AGENTS.md's fast tier in its worker with `MANYHANDS_REQUIRE_SANDBOX=0` and `--no-fail-fast` and to report in its comment each failing test, the skipped (`sandbox_or_skip`) tests' count and `factory::stage_tests::the_probe_sees_the_host`'s result; it changes no code, and its result is filed as findings | the report, with the run |
| `rate_limit_event` (Cycle 07b's rule) | every such line in every Claude run's raw log: its `status`, `rateLimitType` and whether the run then ended | each line |
| A usage limit and Claude's exit status (Cycle 07b's U-2) | if a Claude run ends at a usage limit: its exit status, its last events, whether the dispatcher counted it `rate_limited` | the run, or "none seen" |
| Events and patterns (Cycle 07b's K-2) | each harness's error events in the raw logs against `src/factory/harness.rs`'s shapes and patterns; any mismatch filed | per harness |
| A forged error event (Cycle 07b's decision 15) | in each run that ended non-zero, whether its matching error event is the harness's own (its position and form in the raw log), and whether any run's text holds an error event shape the harness did not emit | the run, or "none seen" |
| The ChatGPT login's life (Cycle 07b's decision 21) | the time of `factory login --harness opencode` and of the first OpenCode run that fails for its login | hours, or "at least" the Cycle's span |
| Codex | not measured (Cycle 07b's decision 21) | — |

The rule from `rate_limit_event` (decision 6) is written only if a real usage limit ends a run, against that real line, in a ticket the agent works in normal mode with a unit test built from the logged line in `src/factory/harness_tests.rs`, red first; the factory then moves to the new build (Part B).

## Part H: Retiring The Loop (K-7)

After the first four tickets have closed through the factory, the agent files a ticket (shown to the owner first, R-8), queues it, and the factory works it. Its body lists B-15's surface:

- delete `scripts/ticket-loop`;
- remove the skill's "Loop mode" section and every loop sentence of B-15, including the description's "run repeatedly in a loop" and the "loop-friendly" line, so that the skill has normal mode and factory mode; remove `references/formats.md`'s loop-only sections and loop sentences, keeping what normal mode uses;
- `AGENTS.md:27`: drop "`scripts/ticket-loop`'s box"; `AGENTS.md:194-196`: remove the sentence "Its loop runs in sandbox clones without the main checkout's registration; C3 does not change that skill." and keep the bullet's first sentence, which also covers normal mode (R-23);
- the operations reference: remove "The sole existing exception … general fallback.";
- leave every historical document as it is; keep the skill's `## Factory mode` line and path (B-13).

The guard allows all of it (B-3: nothing under `.manyhands/`). Its implementer runs the checks AGENTS.md's "Factory workers" gives it (the static gates at `review_ready`) and a case-insensitive search that no live file still names the loop. The loop's clone and state on the owner's machine (`~/work/src/manyhands-loop`, its cache and harness homes) are the owner's to delete.

## Part I: The Other Tickets And Follow-Ups (K-8)

- **The hub follow-up**, filed in Task 0 with the Cycle document's obligations on it, Cycle 08's obligation 5 among them.
- **vh-0ry0a**: a comment that RFC decision 18 supersedes it for factory agents, whose workers run with their own environments and identities, and that it is proposed for closure; the owner decides, and a close is theirs to approve.
- **vh-0tcrp**: a comment saying that the factory, which publishes over SSH with its own managed key, needed nothing more of it than Cycle 03's local-only registrations; what the ticket lists as left stands.
- **Findings**: each defect or gap the runs show, unless this Cycle fixes it (R-7), is filed as a ticket and listed in the ledger; among them, the `manyhands-factory` skill's two sentences on Git in the factory's clones (B-9, R-24).

## Part J: The After-Merge Suite And The Amendments (K-9, K-10)

After the Cycle's last factory merge (the loop's ticket, or a later fix), the agent shows the owner `factory stop`, runs it on their OK, waits until the dispatcher has exited, `poll once`s, updates the main checkout, and runs the full suite once there under Devenv: `devenv shell -- cargo test --all-features --locked --no-fail-fast`, which holds the fast tier, every SSH-harness target, the `repository::local_sync::` unit tests, `editor_feasibility` and the doctests; the desktop tests known to fail under load are rerun alone by exact name. The owner restarts the factory afterwards if they want it running. Any factory ticket of this Cycle that changed `src/factory/` or the CLI's factory, agent or queue verbs has had the real-sandbox tests run outside the factory before its approval (none of the planned ones does). The agent then asks the owner whether to dispatch native CI.

Amendments, on this Cycle's branch except D-4 (below).

## Evidence And Its Privacy

The evidence is the ticket's comments (one per task, as the plan says), the execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, and evidence files captured when each event happens, under `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/` on this Cycle's branch: `factory status --id --json` and `factory check --json` outputs, `notices.log` lines, `factory.toml`, and excerpts of raw run logs (R-13). Each journey's ledger entry names the tickets, run numbers, workers, ends and outcomes, commits, events, notices and evidence files. This Cycle's branch is published to a public repository. Before a file is captured it is searched for `sk-ant-`, `eyJ`, `access_token`, `refresh_token`, `Bearer `, `BEGIN .*KEY` and the factory key's public line, and any hit is cut; a token renewed during a run is caught by the same search. Nothing is captured from a login's files.

## Testing

This Cycle's branch changes no code. The prerequisite ticket adds two cases to the source filter's policy test (E-1) and runs Part A's checks. The loop's retirement changes no code. A rate-limit rule (Part G), if written, is a library unit test in `src/factory/harness_tests.rs` built from the logged line, red first, then AGENTS.md's tests for its change. The after-merge suite is Part J's.

## Named Edits To Pre-Existing Tests

E-1. `packaging/nix/tests/source-filter.nix`: two cases added to `cases` (Part A step 1), additive.

No other: no test reads `devenv.yaml`, `devenv.nix`, AGENTS.md's text, `scripts/`, `formats.md` or the operations reference; the loop's retirement keeps the two things `src/factory/project_tests.rs` reads of the skill (B-13, B-15); the amendments leave the RFC's Definitions code blocks alone (B-13). A ticket of this Cycle that would edit another test says so in its own body, for the owner's approval.

## Document Amendments

- **D-1, the RFC's "Required evidence"**: dated: the hub is deferred to the follow-up (decision 3); every other journey is this Cycle's, with the ledger as its record, and journey 4 as decision 11 leaves it.
- **D-2, the RFC's "Skills and documents"**: dated: loop mode and `scripts/ticket-loop` were removed by the factory's ticket (its ID), and the skill has normal and factory modes.
- **D-3, the RFC's "Suggested Cycles"**: dated, after Cycle 08b's sentence: its hub went to the follow-up.
- **D-4, the Wave 07 document** (a managed document, with `document save`): the Cycle 08b section's box "The PRD's journeys with real harnesses, and a hub serving two repositories" split in two, the journeys ticked and the hub left open with the follow-up's ID; the follow-up under "Related tickets"; "Reviewed and closed" ticked only after `ticket close` merges this Cycle.

## Rulings

R-1. **The owner's steps stay the owner's.** `factory setup`, `login`, `run` (and every restart), `approve --digest`, the `kill -9`, the account's clones and shells, and a park's resolution are the owner's (Cycle 08's decision 11; decision 1); approvals are decision 16's. Cost if wrong: an agent acting as the operator without the operator's consent.

R-2. **`tun` is out of scope** (departure 1). Cost if wrong: none; the key does not exist.

R-3. **`run_timeout_minutes = 360`.** The implementer's checks are the static gates, the relevant tests and the SSH targets AGENTS.md's table selects (Cycle 08's decision 5); the SSH tier alone took 1 h 43 min in Cycle 08's gate, a worker's first build is cold, and S-4 runs the whole fast tier (2 h 36 min outside a sandbox in Cycle 08's gate). The owner confirms it with `factory.toml`. Cost if wrong: a run ended early counts as a run without a commit; raise it.

R-4. **One worker per agent.** Builds share the dispatcher's control group until vh-bd835, and memory pressure has ended sessions on this machine. Cost if wrong: slower work; a second implementer can be added once the first wave has closed, if the owner asks.

R-5. **No `home_sources`** (departure 7). The account's home holds no harness settings (B-18); the skills and AGENTS.md come from the worktree. Cost if wrong: a run that misses a setting; add it and restart.

R-6. **Worker names** `claude-implementer-1`, `opencode-reviewer-1`, `claude-closer-1`: without spaces (Cycle 08's U-5), naming the harness and the role. The owner may choose others with `factory.toml`; a later rename is a new identity (Cycle 06's decision 4). Cost if wrong: none before the first run.

R-7. **Fixes land on main through their own tickets.** A defect that blocks the runs is fixed in a ticket the agent works in normal mode and the owner approves; a fix to the factory's code also moves the pin (Part B). Anything else is filed. Cost if wrong: a fix on this Cycle's branch, which the factory would not see until the Cycle closes.

R-8. **Staged tickets are real and say what they stage.** Each does real, small work and names its purpose in its body; the owner sees each text before it is filed. Cost if wrong: misleading history.

R-9. **Journey 7's conflict is a change to `type`** (B-9), timed during the first run, which changes the status. Cost if wrong: an edit that merges cleanly shows no park; try again on another ticket's first run.

R-10. **Journey 7's stuck mark from two stops** (B-8), each only when vh-dbkt0's run is the only live run and has committed, re-checked after the owner's OK, unless runs end without commits on their own first. Cost if wrong: another ticket's run stopped and counted, which a clear undoes.

R-11. **Journey 5's change is a person's.** The guard refuses agents' changes to definitions (B-3), so the prompt change is a ticket the agent works in normal mode: a change the first runs motivate (a prompt sentence a harness misread, say), or else one the owner picks; one agent's prompt only, merged while another agent has a run going, so that the others are seen to carry on. Cost if wrong: no pause shown, if the change touches every agent.

R-12. **Journey 2's reviewer half, if it does not happen on its own**, is staged by the owner adding a real requirement in a published comment at one ticket's `review_ready`. Cost if wrong: none; a requirement the reviewer rightly enforces.

R-13. **The evidence is the ticket's comments, the ledger and captured evidence files**, each line checked for secrets. Cost if wrong: evidence that leaks a token.

R-14. **Codex is not measured** (Cycle 07b's decision 21). Cost if wrong: its profile stays unproven, as it is.

R-15. **No scratch factory from the owner's account while the factory runs** (B-7). Cost if wrong: `factory_running` refusals in one account or the other.

R-16. **The pin is the filter fix's published commit, by revision in the URL.** It holds Cycle 08 and stays reachable from main once the ticket merges; a pin cannot name the merge it is part of. Cost if wrong: one more step to move it (edit the URL, then `devenv update manyhands`).

R-17. *Withdrawn in revision 2*: OpenCode stays the system's 2.2.1 (B-11).

R-18. **The checkout is not the factory clone.** The dispatcher runs in `~/manyhands`; it never enters `clones/manyhands`. Cost if wrong: confusion only; `.devenv` is ignored by Git.

R-19. **The agent writes with a build of current main.** Ticket and comment writes from the owner's main checkout use `target/debug/manyhands-cli`, rebuilt from current main whenever main has changed `src/` (the registry's migrations live in the library) and no factory run is building; the pinned Devenv build is the factory account's (K-1's AGENTS.md sentence). Cost if wrong: an older build on the owner's registry, which a newer one may have migrated.

R-20. **Moving the pin: stop and wait for the exit, close the pin's ticket, pull, restart, no factory verb between** (Part B). Cost if wrong: a newer build migrating the registry under a draining older dispatcher, or workers taking up the new pin first.

R-21. **No forwarded agent near the factory.** The agent's reads use `ssh -a`; the owner enters the account with `ssh -a` or `sudo -iu deckhand`, so the factory's `tmux` holds no `SSH_AUTH_SOCK` of the owner's. Cost if wrong: the dispatcher's shell could reach the owner's keys.

R-22. **Journey 2's closer half by a failing check after a clean merge** (Part F). A conflict would park the ticket before the closer runs and void the approval (B-9, B-10). Cost if wrong: none; the conflict case is journey 7's.

R-23. **Only the loop's sentence of `AGENTS.md:194-196` goes**; its first sentence also covers normal mode. Cost if wrong: a sentence that outlives its reason, for a later edit.

R-24. **The skill's `:286` governs a park's resolution** over its `:299`, which a finding asks to reconcile. Cost if wrong: none; the RFC gives the operator the resolution.

R-25. **The factory after the Cycle.** It stays set up; whether it keeps running is the owner's choice at closure; between sessions nobody reads the notices (decision 8). Cost if wrong: notices unread for a while.

R-26. **The agent's normal-mode tickets** (Part A, journey 5, a rate-limit rule) follow AGENTS.md's Dogfooding Workflow: their own worktree, an independent review of the diff, the owner's approval, `ticket close`; no GitHub pull request. Cost if wrong: none; a pull request can be added if the owner asks.

## Unverified

U-1. Devenv for an untrusted user: the first `devenv shell` in the account may build from source what only substituters the system does not trust would provide. Part B shows it.

U-2. The flake builds `manyhands-cli` once the filter admits the JSON: no other file is known to be missing (no `build.rs`, no Git dependencies), but the licence-notices step checks the dependencies against cargo-about's reviewed set (`packaging/nix/package.nix:21-25`), and the CLI has gained direct dependencies since 0.2.2 (`flate2`, `regex`, `sha1`, `toml_edit`, `icu_normalizer`); a notices failure is fixed in the same ticket. Part A shows it.

U-3. What a dispatcher ended by `kill -9` leaves: whether the run's sandbox and harness end with it, and what the restart finds of them. Journey 7's abrupt end shows it.

U-4. Cycle 08's U-2 to U-4 (Part G).

U-5. That the harness checks find `claude` in the Devenv shell's `/nix/store` entries from the dispatcher's `PATH` (B-2); `factory check`'s `harness:claude` row shows it in Task 3, with Part D's fallback.

U-6. A worker's first `devenv shell` evaluates the pinned `manyhands` input too, which fetches its source and may build it once on the machine; the first implementer run shows the time.

## Alternatives Rejected

- **The tools from the laptop's flake** (decision 10): a second pin to keep in step with Devenv's.
- **The stable build on this Cycle's branch** (decision 9): the factory would run from an unmerged branch for the whole Cycle.
- **Two tickets for the filter and the pin**: one ticket's published commit serves as the pin (R-16).
- **OpenCode from Devenv** (R-17 withdrawn): 1.18.34 at the locked `nixpkgs-unstable`; moving that input would also move `claude-code`.
- **A second repository made only for the hub** (decision 3).
- **A scripted harness for journeys 4 and 7** (decisions 4 and 11): not a real harness.
- **A conflict for journey 2's closer half** (R-22).
- **The loop's retirement on this Cycle's branch** (decision 7).
- **A push service for notices** (decision 8).

## Risks

- **Memory.** Three workers can build at once, beside the owner's own sessions, and memory pressure has ended whole sessions here. Mitigation: R-4; the agent runs no cargo while a factory run builds (it reads `factory status` first); the after-merge suite runs with the factory stopped.
- **The ChatGPT login.** An exported login works until its first renewal during a run (Cycle 07b's decision 21); the reviewer's runs then fail and count. Mitigation: the owner signs in again and clears the ticket; the time is a measurement.
- **A defect in the factory.** The first real runs may show one; R-7 says where its fix goes, and the plan's tasks wait for it.
- **Usage.** The owner's Claude and ChatGPT plans pay for every run, S-4's long run included; a usage limit backs a worker off for 30 minutes (B-6).
- **The owner's registration.** The factory closes tickets whose worktrees also exist in the owner's registration; a dirty worktree there stops that registration's retirement of the context, not the factory. Part E's first step checks them.
- **The abrupt end** (decision 12). A dispatcher ended mid-step relies on Manyhands' recovery (`MH-TRUST-002`); a step it cannot finish is a finding, and the factory's data directory stays the owner's to inspect.
