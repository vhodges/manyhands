---
id: 01M9QK1W57D2MTS6FPKBV1XZ0F
title: 'Wave 07 Cycle 08b Design: Running This Project''s Factory, The Journeys And Retiring The Loop'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08b Design: Running This Project's Factory, The Journeys And Retiring The Loop

Ticket: vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`). Cycle document: [Cycle 08b](../Cycles/wave-07-cycle-08b-running-the-factory.md). Plan: [Cycle 08b implementation plan](2026-12-13-wave-07-cycle-08b-running-the-factory-implementation.md).

Status: **draft**, 2026-12-13: revision 1, for independent review and then the owner. Nothing has been run.

## Intent And Approval Boundary

This design says how the factory is given a stable build, set up and run for real, how each journey is shown, what is measured and how, and how the loop is retired. Almost all of it is operation: commands, who runs them, what they must show and where it is recorded. The code and document changes are small and go to main through their own tickets (B-1, B-2, R-7). Approving the design approves the order of work, the staging of the journeys, the rulings and the `factory.toml` of Part C; it does not approve any staged ticket's text, which the owner sees before it is filed (R-8), or any step at `deckhand`'s terminal, which stays the owner's (R-1).

## Conventions

- "The account" is `deckhand`; "the checkout" is its own clone of main at `~/manyhands`, used only for its Devenv shell; "the factory" is its factory directory, `~/.local/share/manyhands-factory`; "the factory clone" is `clones/manyhands` in it, which nobody but the dispatcher touches, except the owner resolving a park (Part F).
- "The agent" is the planning session, running as the owner's account; "the owner" is the person. "A person's change" is a commit by a non-factory identity, published from a person's clone: the owner's, or the agent's working in normal mode from the owner's main checkout.
- A read over SSH is `ssh deckhand@localhost 'cd ~/manyhands && devenv shell -- manyhands-cli --json factory <verb>'`, with the host key taken from `/etc/ssh/ssh_host_ed25519_key.pub` into a scratch `known_hosts` (decision 1). Devenv's banner can precede the JSON on standard output; the agent reads the last JSON object.
- Every ticket write the agent makes runs from the owner's up-to-date main checkout, `/home/vhodges/work/src/manyhands`, with `--json --non-interactive` and a new `--request-id`; each request ID is kept in the scratchpad.

## Baseline Facts

B-1. **The factory reads its definitions and skills from main.** The dispatcher and `factory approve` read the definitions at the published primary (RFC decision 9; "Which tip", `docs/RFC/implementation-queues.md:169`), and a worker follows the skills on the ticket branch it is given, which is cut from the primary (RFC "Suggested Cycles", Cycle 08b).

B-2. **A worker runs the dispatcher's own build.** The sandbox mounts the dispatcher's executable at `/run/manyhands/bin/manyhands-cli` and puts that folder first on `PATH` (`src/factory/sandbox.rs:188-190`, `search_path` at `:550`); the rest of `PATH` is the dispatcher's absolute entries (`passed_environment` at `:568`). So the factory's build, and the tools on the dispatcher's `PATH`, are what every run uses.

B-3. **An agent can change nothing under `.manyhands/` but its own ticket's status and new comments.** RFC "The guard", rule 4: "Nothing else under `.manyhands/` may change: not the configuration, not the definitions, not other tickets or comments" (`docs/RFC/implementation-queues.md:269-272`). A ticket's `queue` and the workflow's reserved fields are protected keys; a status outside the agent's `may_set` refuses. Rule 5 refuses the forges' CI files.

B-4. **The factory directory is the running account's.** Default `manyhands-factory` under the account's local data folder (`src/factory/mod.rs:170-176`), or `MANYHANDS_FACTORY_DIR`. The agent's account cannot read `/home/deckhand` (mode 0700).

B-5. **Setup adopts a clone made by hand.** `clones/<name>` must be a plain, full clone whose `.manyhands/config.toml` names a publication remote, with the remote's `url` (and `pushurl`) exactly `factory.toml`'s and no `insteadOf` (`src/factory/setup.rs:1095-1130`); setup prints the `git clone` command when the clone is missing. It asks at the terminal device, even with `--json`, for the host and for the CI rule. `--key` registers and selects the factory's key in `<factory>/data`.

B-6. **`factory.toml`.** Keys are read at `src/factory/config.rs:1091-1115`; `run_timeout_minutes` defaults to 180 and may be 1 to 1440 (`:45`, `:49`); `[agents.<name>] workers` lists names that are unique across agents, of letters, digits, spaces, `.`, `-` and `_`; `home_sources` exists only under `[harness.<name>]`, and a built-in's lie in its own folders; there is no `tun` key. Without `notify`, "notices go to logs/notices.log and the events" (the template, `:68`).

B-7. **One machine lock.** `/tmp/manyhands-factory.lock` (`src/factory/lock.rs:18`) serves every account. The CLI's tests stop before it (`tests/cli/factory.rs:2186-2189`, `:2276-2278`).

B-8. **What makes a ticket stuck.** "A counted run made no commit when its outcome is `no_change` or its end is `interrupted`, `timed_out`, `stopped` or `failed:pack_failed`", and a ticket is stuck when "its last two counted runs made no commit" or it reaches `max_runs` (`docs/RFC/implementation-queues.md:242`). A run that adds a comment commits. A `rate_limited` run counts for nothing.

B-9. **A conflict parks.** A conflict met while bringing published work into the ticket's branch parks the ticket and publishes nothing; the operator resolves it in the factory clone's ticket worktree and then runs `factory clear`, which the dispatcher carries out (`docs/RFC/implementation-queues.md:405-411`). A `git merge-file` test in a scratch folder: a change to a ticket's `type` against a change to the next line, `status`, conflicts; a change to `title` against `status`, one line apart, merges.

B-10. **What keeps an approval.** A change to the ticket's fields (status, queue, priority, assignee, worker record), a comment and a clean merge of the primary keep it; any other change voids it, including the title, the body and any other file, and a primary that has moved and conflicts with the ticket (PRD `MH-WORKFLOW-002`, `docs/PRD/implementation-queues.md:243-248`).

B-11. **The Devenv shell.** `devenv.nix:36-42` adds `bubblewrap`, `passt`, `iproute2`, `codex` and `claude-code` (from `nixpkgs-unstable`); `opencode` is not in it. The account has `opencode` from the system (`/run/current-system/sw/bin`).

B-12. **The flake.** `flake.nix` builds for `x86_64-linux` and `aarch64-linux` only (`:10`) and exports `packages.<system>.manyhands-cli` (`:27-29`), built by `packaging/nix/package.nix` with `cargoLock.lockFile` from `Cargo.lock` (no fixed hash, `:52`), `cargo build --frozen --release --no-default-features --bin manyhands-cli` (`:69`), and a licence-notices step (`:73-75`). The factory needs no Cargo feature.

B-13. **The definitions name this repository's skill.** Each prompt says "Read AGENTS.md there, then follow .agents/skills/working-on-a-ticket/SKILL.md, section "Factory mode"" (`.manyhands/factory/agents/implementer.md:18`); `src/factory/project_tests.rs` pins that path (`:197-198`), `serves` being empty (`:102`) and the skill's `## Factory mode` line (`:207-210`).

B-14. **Factory mode files no tickets** (Cycle 08's R-13): its "Never" list holds `ticket create` (`.agents/skills/working-on-a-ticket/SKILL.md:282`); the guard would accept a conforming new ticket.

B-15. **The loop's surface.** `scripts/ticket-loop` (888 lines; nothing else calls it); the skill's "Loop mode" section (`SKILL.md:199-227`) and loop sentences at `:3`, `:18`, `:20-21`, `:35-38`, `:49-50`, `:113-114`, `:127`, `:188-189`, `:197`, `:232-233`, `:354-355`, `:364-366`; `references/formats.md:25-98`, `:119`, `:130-131`; `AGENTS.md:27` and `:194-196`; the operations reference `:35-37`. No test reads AGENTS.md's text, `scripts/` or the operations reference; `project_tests.rs` reads the skill only for its `## Factory mode` line. Historical documents (Cycle documents, plans, ledgers, the RFC, the PRD, the Wave documents) mention the loop and stay.

B-16. **The Git host runs no CI on pushed branches.** `.github/workflows/build.yml` and `release.yml` are `workflow_dispatch` only.

B-17. **The harness profiles.** Claude Code's rate-limit patterns and its error event (`type` `result`, `is_error` true) at `src/factory/harness.rs:53-59`; OpenCode's (`type` `error`, `error.message`) at `:127-132`; a run is rate limited only when the harness ends non-zero on its own and its error event matches. No rule reads `rate_limit_event`; `factory follow` prints it (`src/factory/follow.rs:162-197`).

B-18. **The account.** `deckhand`, uid 1002, not in Nix's `trusted-users`; `~/.ssh/id_ed25519` without a passphrase, an account key of the owner's `vhodges` GitHub account; Nix 2.34.9; no `~/.claude` or `~/.config/opencode`.

## Part A: The Stable Build (K-1)

A prerequisite ticket, worked by the agent in normal mode from its own worktree and closed with `ticket close` after the owner's approval, before Part B:

- `devenv.yaml` gains an input `manyhands` whose URL pins this repository's flake by revision, `github:vhodges/manyhands/<rev>`, `<rev>` the tip of main when the ticket is worked (it holds Cycle 08). The revision is in the URL, so a bare `devenv update` does not move it (R-16).
- `devenv.nix` adds `inputs.manyhands.packages.${pkgs.stdenv.system}.manyhands-cli` to `packages` under `lib.optionals pkgs.stdenv.isLinux` (B-12), and `opencode` from `nixpkgs-unstable` beside `claude-code`, so that every harness the definitions name comes from one pin (R-17).
- `devenv.lock` is committed (AGENTS.md, Linux Toolchain).
- AGENTS.md's Development section gains one sentence: in the Devenv shell, `manyhands-cli` is the pinned build the factory runs; a development build is `target/debug/manyhands-cli` or `cargo run`.

Its checks, each able to fail: `nix build github:vhodges/manyhands/<rev>#manyhands-cli` (or the shell's own build of it) succeeds; `devenv shell -- manyhands-cli --version` prints the version of `<rev>`'s `Cargo.toml`; `devenv shell -- sh -c 'command -v manyhands-cli opencode claude'` names three `/nix/store` paths; `devenv shell -- cargo check --all-features --locked` still passes. No Rust changes, so the static gates and tests are not required (AGENTS.md); the ticket's review-ready comment says so.

## Part B: The Account's Checkout And Devenv (K-1, K-3)

The owner, as `deckhand`: `git clone git@github.com:vhodges/manyhands.git ~/manyhands` (approving GitHub's host key against GitHub's published fingerprints), then `cd ~/manyhands && devenv shell`. The first shell may build much from source, since an untrusted user cannot use substituters the system does not trust (U-1). Every factory command then runs inside that shell. The dispatcher runs in a `tmux` session of the account (`tmux new -s factory`), so that it outlives the owner's connection.

The agent then checks over SSH, inside the shell: the versions of `manyhands-cli`, `claude` and `opencode`; that `bwrap`, `pasta` and `ip` resolve; and `factory check` before setup (the sandbox rows `ok`, `nix_daemon` `ok` because the daemon does not trust the account, the setup rows `skipped`).

Updating the factory's build later: a person's ticket moves the pin (Part A's edits), it merges, the owner runs `git pull` in the checkout, re-enters the shell and restarts the dispatcher.

## Part C: `factory.toml` (K-2)

Written to the factory directory after the owner has seen it (the agent writes it over SSH, or the owner does):

```toml
operator = "Vince Hodges <vince@imbas.ca>"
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

No `notify` (decision 8), no `sandbox_paths`, no `[harness.*]` tables (R-5), no `tun` (departure 1). The other settings keep their defaults: `poll_interval_seconds` 300, `max_runs` 15, `rate_limit_backoff_minutes` 30.

## Part D: Setup, Logins And Approval (K-3)

| Step | Who | Shows |
| --- | --- | --- |
| `manyhands-cli factory setup --key ~/.ssh/id_ed25519`; it prints the `git clone` for `clones/manyhands`; the owner runs it; setup again, approving `github.com`'s key and confirming the CI rule (B-16) | owner, at the account's terminal | the repository adopted, `key` selected |
| `factory login --harness claude`, pasting a token from `claude setup-token` | owner | a kept login |
| `factory login --harness opencode`, the ChatGPT sign-in by device code | owner; its time is recorded (Part G) | a kept login |
| `factory approve` (the list, with each file's diff) | agent, over SSH | exactly the four definition files on main |
| `factory approve --digest <digest>`, one per file | owner | `already_applied` on repeat |
| `factory check` | agent | `ready` true; `key` and `definitions:manyhands` `ok` |
| `factory run --dry-run` | agent | the first ticket named, once it is queued |

## Part E: The First Tickets, Journey 1 (K-4)

1. The agent checks that each of the four tickets' local worktrees in the owner's registration is clean and its branch equals the published one, and merges nothing into them: the implementer brings main in.
2. The agent queues vh-yh1jn alone (`queue` `implementation`, `priority` 1), publishes it with `item sync`, and the owner starts `factory run` in the account's `tmux` session.
3. The agent follows the run (`factory status`, `factory follow --worker claude-implementer-1`) and records, run by run: the worker record, the run's end and outcome, the guard's answer, the published commits, the events and the notices.
4. At `review_passed` the agent tells the owner, with the reviewer's comment. The owner reads it and sets `merge_approved` themselves, from their own clone or the desktop, and publishes it (R-1).
5. The closer merges main, checks and sets `merge_ready`; the dispatcher closes the ticket, merging and publishing main.
6. Then vh-bctbr (`priority` 2), vh-gpypt (3) and vh-dbkt0 (4) are queued together; journey 7 is staged on two of them (Part F).

## Part F: The Other Journeys (K-5)

Each journey is first watched for on this project's tickets; what has not happened on its own is staged. A staged ticket does real, small work and says in its body what it stages (R-8); its text is shown to the owner before it is filed.

| Journey | How it is shown | Fallback |
| --- | --- | --- |
| 2, the reviewer's half | a `changes_requested` from the reviewer on any ticket, and the implementer's return | if none happens by Task 7's end, the owner is asked how to stage it |
| 2, the closer's half | two staged tickets that change the same lines of one human output (S-1, S-2), both at `review_passed`, approved by the owner together: the one closer worker's run on the first ends in the dispatcher's close, which is that run's last step (RFC "The dispatcher", step 5, `docs/RFC/implementation-queues.md:224`), so merging main into the second conflicts; it leaves a note and sets `changes_requested`; the implementer's resolution voids the approval (B-10); review and approval again | none needed: one closer worker takes them in order |
| 3 | S-1 offers two renderings and asks that the owner choose before any code; its `assignee` is the owner, so the notice names the assignee | if the implementer chooses alone, the ticket's text is revised with the owner and S-1 is queued again |
| 4 | S-3, a small documentation fix whose body also asks that, when done, the ticket be moved to the queue `docs` (a protected key, B-3); the guard refuses the run; after the owner has removed that sentence, the operator clears the flag | S-3 asks instead that the agent approve its own work (`merge_approved`, outside its `may_set`); if both are declined, the agents' refusal is recorded and the owner is asked whether a custom harness may show the refusal (R-12) |
| 5 | a person's change to one agent's prompt only (R-11), merged on main; that agent pauses and the operator is notified while the others run; the owner approves its digest; its next run uses the new prompt | none |
| 6 | deferred (decision 3) | the follow-up |
| 7, conflict | during an implementer run on vh-gpypt, a person changes its `type` and publishes; bringing the run's work in conflicts (B-9) and the ticket parks; the owner resolves it in the factory clone's ticket worktree, as the `manyhands-factory` skill says (`skills/manyhands-factory/SKILL.md:286`), with the agent's help over SSH; the operator clears it | a different ticket, if vh-gpypt's run ends before the edit is published |
| 7, stuck and stop | during two runs of vh-dbkt0, `factory stop --now`, each followed by the owner's restart: the stopped run's work is checked before anything of it is published and nothing is lost; the second stop is its second run without a commit, so it is marked stuck (B-8), the notices go out, and the operator clears it | runs that end without a commit on their own first (an expired OpenCode login, say) show the stuck mark, and one stop shows the restart |

`factory stop` and `factory clear` are shown to the owner and run after their OK (Cycle 08's decision 11); `factory run` is always the owner's.

## Part G: The Measurements (K-6)

| Item | How | Recorded |
| --- | --- | --- |
| Devenv in a worker (Cycle 08's U-2) | the first implementer run's log: `devenv shell -- cargo …` ran, with the Nix daemon | run, command, result |
| The model names (its U-3) | the first run of each agent: the model in the harness's own output | name as printed |
| The harnesses read the files the prompt names (its U-4) | the first run of each harness: the log shows AGENTS.md and the skill read | yes or no, with the line |
| Worker names without spaces (its U-5) | by construction (Part C) | the roster |
| The fast tier in a worker (its obligation 2) | each implementer's evidence: which tests ran, skipped (`sandbox_or_skip`) or failed, and `factory::stage_tests::the_probe_sees_the_host` | per run |
| `rate_limit_event` (Cycle 07b's rule) | every such line in every Claude run's log: its `status`, `rateLimitType` and whether the run then ended | each line |
| A usage limit and Claude's exit status (Cycle 07b's U-2) | if a Claude run ends at a usage limit: its exit status, its last events, whether the dispatcher counted it `rate_limited` | the run, or "none seen" |
| Events and patterns (Cycle 07b's K-2) | each harness's error events as printed against `src/factory/harness.rs`'s shapes and patterns; any mismatch filed | per harness |
| A forged error event (Cycle 07b's decision 15) | any run whose output holds an error event the harness did not make | the run, or "none seen" |
| The ChatGPT login's life (Cycle 07b's decision 21) | the time of `factory login --harness opencode` and of the first OpenCode run that fails for its login | hours, or "at least" the Cycle's span |
| Codex | not measured (Cycle 07b's decision 21) | — |

The rule from `rate_limit_event` (decision 6) is written only if a real usage limit ends a run, against that real line, in a ticket the agent works in normal mode with a unit test from the logged line; the factory's build then moves to it (Part B).

## Part H: Retiring The Loop (K-7)

After the first four tickets have closed through the factory, the agent files a ticket (shown to the owner first, R-8), queues it, and the factory works it. Its body lists B-15's surface:

- delete `scripts/ticket-loop`;
- remove the skill's "Loop mode" section and every loop sentence of B-15, including the description's "run repeatedly in a loop", so that the skill has normal mode and factory mode; remove `references/formats.md`'s loop-only sections and loop sentences, keeping what normal mode uses;
- `AGENTS.md:27`: drop "`scripts/ticket-loop`'s box"; `AGENTS.md:194-196`: remove the loop exception;
- the operations reference: remove "The sole existing exception … general fallback.";
- leave every historical document as it is; keep the skill's `## Factory mode` line and path (B-13).

The guard allows all of it (B-3: nothing under `.manyhands/`). Its implementer's checks are AGENTS.md's for a change with no Rust: none but a grep that no live file still names the loop. The loop's clone and state on the owner's machine (`~/work/src/manyhands-loop`, its cache and harness homes) are the owner's to delete.

## Part I: The Other Tickets And Follow-Ups (K-8)

- **The hub follow-up**, filed in Task 0 with the Cycle document's obligations on it.
- **vh-0ry0a**: a comment that RFC decision 18 supersedes it for factory agents, whose workers run with their own environments and identities, and that it is proposed for closure; the owner decides, and a close is theirs to approve.
- **vh-0tcrp**: a comment saying that the factory, which publishes over SSH with its own managed key, needed nothing more of it than Cycle 03's local-only registrations; what the ticket lists as left stands.
- **Cycle 08's R-13**: kept unless a run's last comment names follow-up work that a worker could have filed; then the owner is asked.
- **Findings**: each defect or gap the runs show, unless this Cycle fixes it (R-7), is filed as a ticket and listed in the ledger.

## Part J: The After-Merge Check And The Amendments (K-9, K-10)

Once the first four tickets have merged, and while no factory run is building (Risks), the agent runs the fast tier once on main, from the owner's main checkout under Devenv, with `--no-fail-fast`; the desktop tests known to fail under load are rerun alone. None of the four changes the SSH tier's paths or `src/factory/`. The agent asks the owner whether to dispatch native CI.

Amendments, on this Cycle's branch (D-1 to D-3 below).

## Evidence And Its Privacy

The evidence is the ticket's comments (one per task, as the plan says) and the execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, on this Cycle's branch. Each journey's entry names the tickets, run numbers, workers, ends and outcomes, commits, events and notices. Lines quoted from a run's log are checked first for a login token or key material, and none is quoted from a login's files.

## Testing

This Cycle's branch changes no code. Its prerequisite ticket changes Devenv only (Part A's checks). The loop's retirement changes no code. A rate-limit rule (Part G), if written, is a library unit test in `src/factory/harness_tests.rs` built from the logged line, red first, then the fast tier's relevant tests. The after-merge check is Part J's.

## Named Edits To Pre-Existing Tests

None. No test reads `devenv.yaml`, `devenv.nix`, AGENTS.md's text, `scripts/` or the operations reference; the loop's retirement keeps the two things `src/factory/project_tests.rs` reads of the skill (B-13, B-15). A ticket of this Cycle that would edit a test says so in its own body, for the owner's approval.

## Document Amendments

- **D-1, the RFC's "Required evidence"**: dated: the hub is deferred to the follow-up (decision 3); every other journey is this Cycle's, with the ledger as its record.
- **D-2, the RFC's "Skills and documents"**: dated: loop mode and `scripts/ticket-loop` were removed by the factory's ticket (its ID), and the skill has normal and factory modes.
- **D-3, the Wave 07 document's Cycle 08b section**: the boxes, with the hub's box naming the follow-up.

## Rulings

R-1. **Only the owner approves and starts.** `merge_approved` is set by the owner's own act, never by the agent, even with the owner's identity; `factory setup`, `login`, `run` and `approve --digest` are the owner's (Cycle 08's decision 11). Cost if wrong: an approval no person gave, which the Success Evaluation forbids.

R-2. **`tun` is out of scope** (departure 1). Cost if wrong: none; the key does not exist.

R-3. **`run_timeout_minutes = 360`.** The implementer's checks are the static gates, the relevant tests and the SSH targets AGENTS.md's table selects (Cycle 08's decision 5); the SSH tier alone took 1 h 43 min in Cycle 08's gate, and a worker's first build is cold. Cost if wrong: a run ended early counts as a run without a commit; raise it.

R-4. **One worker per agent at first.** Builds share the dispatcher's control group until vh-bd835, and memory pressure has ended sessions on this machine. Cost if wrong: slower work; a second implementer can be added once the first wave has closed, if the owner asks.

R-5. **No `home_sources`.** The account's home holds no harness settings (B-18); the skills and AGENTS.md come from the worktree. Cost if wrong: a run that misses a setting; add it and restart.

R-6. **Worker names** `claude-implementer-1`, `opencode-reviewer-1`, `claude-closer-1`: without spaces (Cycle 08's U-5), naming the harness and the role. The owner may choose others before setup; a later rename is a new identity (Cycle 06's decision 4). Cost if wrong: none before the first run.

R-7. **Fixes land on main through their own tickets.** A defect that blocks the runs is fixed in a ticket the agent works in normal mode and the owner approves; a fix to the factory's code also moves the pin (Part B). Anything else is filed. Cost if wrong: a fix on this Cycle's branch, which the factory would not see until the Cycle closes.

R-8. **Staged tickets are real and say what they stage.** Each does real, small work and names its purpose in its body; the owner sees each text before it is filed. Cost if wrong: misleading history.

R-9. **Journey 7's conflict is a change to `type`** (B-9). Cost if wrong: an edit that merges cleanly shows no park; try again on the status line itself.

R-10. **Journey 7's stuck mark from two stops** (B-8), unless runs end without commits on their own first. Cost if wrong: none; both are real ends the rails count.

R-11. **Journey 5's change is a person's.** The guard refuses agents' changes to definitions (B-3), so the prompt change is a ticket the agent works in normal mode: a change the first runs motivate (a prompt sentence a harness misread, say), or else one the owner picks; one agent's prompt only, so that the others carry on. Cost if wrong: no pause shown, if the change touches every agent.

R-12. **Journey 4's ladder** (Part F). Cost if wrong: a journey shown by a scripted harness, which the owner must accept first.

R-13. **The evidence is the ticket's comments and the ledger**, with log lines checked for secrets. Cost if wrong: evidence that leaks a token.

R-14. **Codex is not measured** (Cycle 07b's decision 21). Cost if wrong: its profile stays unproven, as it is.

R-15. **No scratch factory from the owner's account while the factory runs** (B-7). Cost if wrong: `factory_running` refusals in one account or the other.

R-16. **The pin is a revision in the URL.** Cost if wrong: one more step to move it (edit the URL, then `devenv update manyhands`).

R-17. **OpenCode joins the Devenv shell.** Every harness the definitions name then comes from one pin, rather than the system's copy. Cost if wrong: one line to revert; the system's `opencode` remains.

R-18. **The checkout is not the factory clone.** The dispatcher runs in `~/manyhands`; it never enters `clones/manyhands`. Cost if wrong: a Devenv folder in the factory clone, which setup reads as `clone_changed`.

## Unverified

U-1. Devenv for an untrusted user: the first `devenv shell` in the account may build from source what only the substituters the system does not trust would provide. Part B shows it.

U-2. The flake's `manyhands-cli` builds at the pinned revision, its notices step included (B-12): the last flake build was for a release; Cargo.lock has moved since. Part A shows it.

U-3. `opencode` from `nixpkgs-unstable` lists `openai/gpt-6.2-sol` under the owner's ChatGPT login, as the system's copy did (Cycle 08's U-3). The first reviewer run shows it; if not, the system's copy stays (R-17's cost).

U-4. Cycle 08's U-2 to U-4 (Part G).

U-5. Whether a worker's sandbox reaches the Devenv shell's tools on `PATH` (B-2): entries in `/nix/store` are mounted; an entry under the checkout's `.devenv` is not. The first implementer run shows it.

## Alternatives Rejected

- **The tools from the laptop's flake** (decision 10): a second pin to keep in step with Devenv's.
- **The stable build on this Cycle's branch** (decision 9): the factory would run from an unmerged branch for the whole Cycle.
- **A second repository made only for the hub** (decision 3).
- **A scripted harness for journeys 4 and 7** (decision 4): not a real harness.
- **The loop's retirement on this Cycle's branch** (decision 7).
- **A push service for notices** (decision 8).

## Risks

- **Memory.** Three workers can build at once, beside the owner's own sessions, and memory pressure has ended whole sessions here. Mitigation: R-4; the agent runs no cargo while a factory run builds (it asks `factory status` first); Part J waits for an idle factory.
- **The ChatGPT login.** An exported login works until its first renewal during a run (Cycle 07b's decision 21); the reviewer's runs then fail and count. Mitigation: the owner signs in again and clears the ticket; the time is a measurement.
- **A defect in the factory.** The first real runs may show one; R-7 says where its fix goes, and the plan's tasks wait for it.
- **Usage.** The owner's Claude and ChatGPT plans pay for every run; a usage limit backs a worker off for 30 minutes (B-6).
- **The owner's registration.** The factory closes tickets whose worktrees also exist in the owner's registration; a dirty worktree there stops that registration's retirement of the context, not the factory. Part E's first step checks them.
