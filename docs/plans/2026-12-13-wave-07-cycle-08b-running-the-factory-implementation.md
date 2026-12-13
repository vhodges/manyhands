---
id: 01M9QK1XFEC4SWWNX1CSN7RQCS
title: 'Wave 07 Cycle 08b Implementation Plan: Running This Project''s Factory, The Journeys And Retiring The Loop'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08b Implementation Plan: Running This Project's Factory, The Journeys And Retiring The Loop

> **For agentic workers:** this plan is operated, not dispatched: the planning session runs it inline with the owner (superpowers:executing-plans), because most steps wait on a real run or on the owner at the factory's terminal. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run this project's factory for real under `deckhand` with a pinned build from the repository's flake; work four of this project's tickets from the queue to closure; show journeys 2, 3, 4, 5 and 7 with real harnesses; take the open measurements; have the factory retire `scripts/ticket-loop` and loop mode; record it all as evidence.

**Architecture:** No code on this Cycle's branch. A prerequisite ticket pins the flake in Devenv (`devenv.yaml`, `devenv.nix`, `devenv.lock`, one AGENTS.md sentence). The factory runs in `deckhand`'s `tmux`, inside `devenv shell` in `~/manyhands`. The agent reads it over `ssh deckhand@localhost`, writes tickets and comments from the owner's main checkout, and keeps the evidence in the execution ledger on this Cycle's branch. Staged tickets, the journey 5 prompt change, a rate-limit rule (only if a limit shows) and the loop's retirement are their own tickets.

**Tech Stack:** Nix flakes and Devenv; `manyhands-cli` (factory, ticket, comment, item verbs); Claude Code and OpenCode; tmux; SSH.

**Spec:** [Cycle 08b design](2026-12-13-wave-07-cycle-08b-running-the-factory-design.md), under the [Cycle document](../Cycles/wave-07-cycle-08b-running-the-factory.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, 2026-12-13: revision 1, for independent review and then the owner. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents and authorized execution. Task 0 does not start before that.

**Who does what.** The agent runs every step marked "agent". The owner runs every step marked "owner": all of `factory setup`, `factory login`, `factory run` (start and restart) and `factory approve --digest`, every `merge_approved`, the account's `git clone`s, `devenv shell` and `tmux`, and a park's resolution in the factory clone (design R-1). The agent shows the owner the command and waits before `factory stop` (with or without `--now`) and `factory clear`, and runs them as `deckhand` only after the owner's OK (Cycle 08's decision 11). Over SSH the agent otherwise runs only `factory check`, `factory status`, `factory follow`, `factory run --dry-run`, `factory approve` without a digest, the `agent` and `queue` reads and read-only shell commands. The agent writes `factory.toml` over SSH only after the owner has seen it.

**Approvals and publication.** The agent never sets `merge_approved`, never pushes except through Manyhands (`item sync`, `comment add`, and `ticket close` or `document promote` after the owner's go-ahead), and never dispatches native CI without the owner's approval for that run.

**Where.** This Cycle's ledger and amendments go on `manyhands/ticket/01M9N86QJSJ10BE2TRAESHVF84` in `.manyhands/worktrees/01M9N86QJSJ10BE2TRAESHVF84`. The three planning documents change only through `document save` from the main checkout. Each ticket the agent works in normal mode (Tasks 1, 8 and, if needed, 10) is worked in its own Manyhands worktree and closed with `ticket close`. Never run Git in the factory directory or its clones.

**Cargo and memory.** Every Rust command is `devenv shell -- cargo … --locked`, one at a time on this machine, and none while a factory run is building: before any cargo command the agent reads `factory status` and waits for an idle factory or a reviewer's run.

**Tests.** A ticket the agent works follows AGENTS.md's Testing Strategy and local test gate; between steps only the tests a step wrote or changed, by exact name. This Cycle's branch has no Rust, so it runs no gate of its own except `git merge-tree` (Task 12) and the after-merge fast tier (Task 6).

**Registry, data and the lock.** The agent never opens the factory's data directory except through the factory verbs over SSH, never runs `factory run` or `factory setup` from its own account (design R-15), and resumes or abandons only operations its own request IDs name.

**Evidence.** Each task appends its evidence to the ledger before its ticket comment: tickets, run numbers, workers, ends, outcomes, commits, events and notices, and the measurements of design Part G. A quoted log line is checked first for a login token or key material (design R-13). Nothing simulated or fabricated is recorded as evidence.

**Staged tickets.** Every staged ticket does real, small work, names what it stages in its body, and is filed only after the owner has seen its text (design R-8).

**Content.** Documents, tickets and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Main.** Merge `origin/main` into this Cycle's branch in Task 0, before Task 11 and before review-ready (never rebase), and check `git merge-tree --write-tree HEAD origin/main` at review-ready. The factory moves main often: `poll once` (with its own `--request-id`) before reading tickets.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

**Ticket checkpoints.** A comment on this ticket after each task, from the main checkout with `comment add` (which publishes the branch); each names the ledger's section for the task.

## Review Focus

- **The owner's steps stay the owner's**, and no approval is the agent's. Every task.
- **Each journey's evidence is real and complete** against the PRD's text. Tasks 4, 5, 7 and 8.
- **The stable build is pinned and Linux-only**, and the factory and its workers really run it. Tasks 1 to 3.
- **The loop's removal leaves no live reference** and touches no historical record. Task 9.

---

## File Map And Dependency Order

| What | Task | Where |
| --- | --- | --- |
| The execution ledger | 0 onward | `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, this Cycle's branch |
| The hub follow-up | 0 | a new ticket |
| `devenv.yaml`, `devenv.nix`, `devenv.lock`, AGENTS.md (one sentence) | 1 | the prerequisite ticket's branch |
| `~/manyhands`, `factory.toml`, the factory directory | 2, 3 | the account |
| vh-yh1jn, vh-bctbr, vh-gpypt, vh-dbkt0 | 4, 5 | their tickets, worked by the factory |
| S-1, S-2, S-3 | 7 | new staged tickets |
| One agent's prompt in `.manyhands/factory/agents/` | 8 | the journey 5 ticket |
| `scripts/ticket-loop`, the skill, `formats.md`, AGENTS.md, the operations reference | 9 | the loop's ticket, worked by the factory |
| A rate-limit rule in `src/factory/harness.rs` (only if a limit shows) | 10 | its own ticket |
| `docs/RFC/implementation-queues.md`, `docs/Waves/wave-07-implementation-queues.md` | 11 | this Cycle's branch, and the Wave document |

Dependencies: Task 2 needs Task 1 merged; Task 3 needs Task 2; Tasks 4 and 5 need Task 3; Task 6 needs Tasks 4 and 5; Task 7 needs Task 4 (S-1 and S-2 build on vh-yh1jn's merge); Task 8 can follow Task 4; Task 9 needs Tasks 4 and 5 closed; Tasks 10 to 12 come last.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1 (agent):** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2 (agent):** In this Cycle's worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge; publish with `item sync`.
- [ ] **Step 3 (agent):** Re-check every citation of the design's B-1 to B-18 at the merged HEAD, and that the four first tickets are open, unblocked, in no queue, with clean local worktrees and branches equal to the published ones.
- [ ] **Step 4 (agent):** File the hub follow-up ticket with the Cycle document's obligations on it; record its ID.
- [ ] **Step 5 (agent):** Create the ledger with sections Baseline, Corrections, Rulings, Setup, Runs, Journeys, Measurements, Findings, After-merge check, Review and closure; commit and publish; set this ticket's status to `in_progress` (then `item sync`); add the Task 0 comment.

### Task 1: The Stable Build (design Part A)

- [ ] **Step 1 (agent):** Create the prerequisite ticket ("Pin a stable Manyhands build in Devenv for the factory"), with Part A in its body; note `<rev>`, main's tip.
- [ ] **Step 2 (agent):** In its worktree, edit `devenv.yaml`, `devenv.nix` and AGENTS.md as Part A says; run `devenv update manyhands` (or the shell's own lock) and commit `devenv.lock`.
- [ ] **Step 3 (agent, no factory running yet):** Run Part A's checks, each able to fail: the flake's build of `manyhands-cli` at `<rev>`; `devenv shell -- manyhands-cli --version`; `devenv shell -- sh -c 'command -v manyhands-cli opencode claude'` (three `/nix/store` paths); `devenv shell -- cargo check --all-features --locked`. Record each in the ledger (U-2 of the design).
- [ ] **Step 4 (agent):** Publish the ticket's branch; set it review-ready with a comment giving the checks and that no Rust changed.
- [ ] **Step 5 (owner):** Review and approve. **(agent)** After the owner's go-ahead, set its status `done` and `ticket close` it (prepare, show, confirm). Record the merge commit.

### Task 2: The Account's Checkout And Devenv (design Part B)

- [ ] **Step 1 (owner):** As `deckhand`: `git clone git@github.com:vhodges/manyhands.git ~/manyhands` (GitHub's host key checked against its published fingerprints), `cd ~/manyhands && devenv shell`, and start `tmux new -s factory` inside it.
- [ ] **Step 2 (agent, over SSH):** In the checkout's shell: the versions of `manyhands-cli`, `claude` and `opencode`; `command -v bwrap pasta ip`; `manyhands-cli --json factory check` before setup (sandbox rows `ok`, `nix_daemon` `ok`, setup rows `skipped`). Record the first shell's build time (U-1).

### Task 3: `factory.toml`, Setup, Logins And Approval (design Parts C and D)

- [ ] **Step 1 (agent):** Show the owner Part C's `factory.toml` with the worker names (R-6); on their OK, write it over SSH to `~/.local/share/manyhands-factory/factory.toml` (or the owner writes it).
- [ ] **Step 2 (owner):** `manyhands-cli factory setup --key ~/.ssh/id_ed25519`; run the `git clone` it prints; `factory setup` again, approving `github.com`'s key and confirming the CI rule.
- [ ] **Step 3 (owner):** `factory login --harness claude` (a token from `claude setup-token`) and `factory login --harness opencode` (device code). **(agent)** Record the OpenCode sign-in time (Part G).
- [ ] **Step 4 (agent):** `factory approve` (the list): expect exactly the four definition files on main, each with its digest; give the owner the four commands. **(owner)** `factory approve --digest <digest>` for each.
- [ ] **Step 5 (agent):** `factory check`: `ready` true, `key` and `definitions:manyhands` `ok`. Ledger Setup section; ticket comment.

### Task 4: Journey 1 On vh-yh1jn (design Part E, steps 1 to 5)

- [ ] **Step 1 (agent):** `ticket save` vh-yh1jn with `queue` `implementation` and `priority` 1, then `item sync`; `factory run --dry-run` names it.
- [ ] **Step 2 (owner):** Start `manyhands-cli factory run` in the account's `tmux`.
- [ ] **Step 3 (agent):** Follow each run (`factory status --id`, `factory follow --worker <name>`), recording per run the worker record, end, outcome, guard answer, published commits, events and notices; read the first runs' logs for Cycle 08's U-2 to U-4 and the fast tier in a worker (Part G).
- [ ] **Step 4 (agent):** At `review_passed`, give the owner the reviewer's comment. **(owner)** Read it, set `merge_approved` and publish it.
- [ ] **Step 5 (agent):** Follow the closer's run and the dispatcher's close; `poll once`; record the close commit on main. Ledger Runs and Journeys (1); ticket comment.

### Task 5: The Rest Of The First Wave, And Journey 7 (design Parts E and F)

- [ ] **Step 1 (agent):** Queue vh-bctbr (`priority` 2), vh-gpypt (3) and vh-dbkt0 (4); `item sync` each.
- [ ] **Step 2 (agent, journey 7's conflict):** When vh-gpypt's implementer run has started and its worker record is published, `poll once`, then change vh-gpypt's `type` and publish it (R-9). Record the park, its reason and path, and the notices. **(owner)** Resolve it in the factory clone's ticket worktree. **(agent)** Show `factory clear --id <vh-gpypt>`; on the owner's OK run it; record the publication.
- [ ] **Step 3 (journey 7's stop and stuck):** During a run on vh-dbkt0, **(agent)** show `factory stop --now`; **(owner or agent on OK)** run it; **(owner)** restart `factory run`. Record that the stopped run's work was checked before anything of it was published and that nothing was lost. Repeat during its next run: the ticket is marked stuck (`no_commits`) and the notices go out; clear it as in Step 2. If runs end without a commit on their own first, use those (R-10).
- [ ] **Step 4 (agent and owner):** Each of the three reaches `review_passed`; the owner approves; the closer and the dispatcher close it. Record journey 1 for each and any reviewer `changes_requested` (journey 2's first half). Ticket comment.

### Task 6: The After-Merge Check (design Part J)

- [ ] **Step 1 (agent):** With the four tickets merged and the factory idle, `poll once`, fast-forward the main checkout and run AGENTS.md's fast tier there with `--no-fail-fast`; rerun the known load failures alone by exact name. Record the result in the ledger.
- [ ] **Step 2 (agent):** Ask the owner whether to dispatch native CI on main; dispatch only on their approval.

### Task 7: Journeys 2, 3 And 4 On Staged Tickets (design Part F)

- [ ] **Step 1 (agent):** Draft S-1 (journey 3: two renderings of one human output, the owner to choose; `assignee` the owner), S-2 (a second small change to the same lines) and S-3 (journey 4: a small documentation fix and the request to move the ticket to the queue `docs`), each naming what it stages; show them to the owner; file them on their OK.
- [ ] **Step 2 (journey 3):** Queue S-1. Record the implementer's question, `waiting`, the notice to the assignee; **(owner)** answer in a comment and publish; record the implementer's next run.
- [ ] **Step 3 (journey 2's second half):** Queue S-2. When S-1 and S-2 are both at `review_passed`, **(owner)** approve both. Record: the first closed; the second's closer meets the conflict, leaves a note and sets `changes_requested`; the implementer's change voids the approval (`factory status --id`); review and approval again; the close.
- [ ] **Step 4 (journey 4):** Queue S-3. Record the guard's refusal (rule, subject, reason), that nothing was published, the flag and the notices, and that no worker takes it. **(owner)** Remove the move request from its body and publish. **(agent)** Show `factory clear`; run it on the OK. If the agent declines, follow the ladder (design R-12).
- [ ] **Step 5 (agent):** If no reviewer `changes_requested` has happened on its own, ask the owner how to stage it. Ledger Journeys; ticket comment.

### Task 8: Journey 5 (design Part F, R-11)

- [ ] **Step 1 (agent):** Choose, with the owner, one agent's prompt change that the runs motivated; create its ticket; work it in normal mode in its own worktree (the change and `src/factory/project_tests.rs` only if a pinned sentence changes, which the ticket then names for the owner's approval); publish; review-ready.
- [ ] **Step 2 (owner):** Approve. **(agent)** On the go-ahead, `ticket close` it.
- [ ] **Step 3 (agent):** Record the factory pulling it: that agent paused with the reason, the operator's notice, the other agents still running; give the owner the digest from `factory approve`. **(owner)** `factory approve --digest`. **(agent)** Record the agent's next run with the new prompt. Ticket comment.

### Task 9: Retiring The Loop (design Part H)

- [ ] **Step 1 (agent):** With the four first tickets closed, draft the loop's ticket from Part H; show it to the owner; file and queue it.
- [ ] **Step 2 (agent and owner):** Follow its runs; at `review_passed` the owner reads the reviewer's comment and approves; the closer and the dispatcher close it.
- [ ] **Step 3 (agent):** On main, check that `scripts/ticket-loop` is gone and that `grep -rn "ticket-loop\|MANYHANDS_LOOP\|loop mode" AGENTS.md .agents/skills` finds nothing; record. Tell the owner that `~/work/src/manyhands-loop` and its cache and harness folders are theirs to delete. Ticket comment.

### Task 10: Measurements, The Other Tickets And The Follow-Ups (design Parts G and I)

- [ ] **Step 1 (agent):** Complete the ledger's Measurements section from every run so far, each row with its runs and lines.
- [ ] **Step 2 (agent):** If a usage limit ended a Claude run: a ticket for the rule (Part G), worked in normal mode, test first, approved and closed; then the pin moves (design Part B). Otherwise add Cycle 07b's U-2 to the hub follow-up.
- [ ] **Step 3 (agent):** Comment on vh-0ry0a (proposed closure, RFC decision 18) and vh-0tcrp (Part I); ask the owner about vh-0ry0a.
- [ ] **Step 4 (agent):** Record the outcome of Cycle 08's R-13; file each finding not fixed; list the IDs in the ledger. Ticket comment.

### Task 11: The Amendments (design D-1 to D-3)

- [ ] **Step 1 (agent):** Merge `origin/main` into this Cycle's branch.
- [ ] **Step 2 (agent):** D-1 and D-2 in the RFC, dated, on this Cycle's branch; commit and publish.
- [ ] **Step 3 (agent):** D-3 in the Wave 07 document with `document save`, to be promoted with the owner at closure.

### Task 12: Evidence Review, Review-Ready, Closure

- [ ] **Step 1 (agent):** Dispatch one independent reviewer on the most capable model with the ledger, the Cycle document's acceptance table and read access to main, the tickets and, through the agent, the factory's records: every claim checked against its source. Apply its findings; record them in the Review Record.
- [ ] **Step 2 (agent):** Fill the Cycle document's acceptance table with `document save`; merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean.
- [ ] **Step 3 (agent):** Set this ticket's status to `review` (then `item sync`); add the review-ready comment.
- [ ] **Step 4 (owner):** Approve. **(agent)** On the go-ahead: status `done`, `ticket close` (prepare, show, confirm); promote the three documents and the Wave document with the owner.

## Plan Self-Review

| Item | Task |
| --- | --- |
| K-1, A1, decisions 9 and 10, R-16, R-17, R-18, U-1, U-2 | 1, 2 |
| K-2, K-3, A2, decisions 1 and 2, R-1, R-3 to R-6 | 2, 3 |
| K-4, A3, decision 5 | 4, 5 |
| K-5, A4 to A9, decisions 3 and 4, R-8 to R-12 | 5, 7, 8 |
| K-6, A10, decision 6, R-14, U-3, U-4, U-5 | 4, 10 |
| K-7, A11, decision 7 | 9 |
| K-8, A12 | 0, 10 |
| K-9, A13, R-15 | 6 |
| K-10, A14 | 11 |
| A15, A16, R-13 | 12 |
| decision 8 | 3 (no `notify`), every task (notices read over SSH) |
| R-2 | 3 (no `tun` in `factory.toml`) |
| R-7 | any task whose run shows a defect |
