---
id: 01M9QK1XFEC4SWWNX1CSN7RQCS
title: 'Wave 07 Cycle 08b Implementation Plan: Running This Project''s Factory, The Journeys And Retiring The Loop'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08b Implementation Plan: Running This Project's Factory, The Journeys And Retiring The Loop

> **For agentic workers:** this plan is operated, not dispatched: the planning session runs it inline with the owner (superpowers:executing-plans), because most steps wait on a real run or on the owner at the factory's terminal; the execution method is the owner's to confirm at approval. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run this project's factory for real under `deckhand` with a pinned build from the repository's flake; work four of this project's tickets from the queue to closure; show journeys 2, 3, 4, 5 and 7 with real harnesses; take the open measurements; have the factory retire `scripts/ticket-loop` and loop mode; record it all as evidence.

**Architecture:** No code on this Cycle's branch. A prerequisite ticket fixes the flake's source filter and pins the flake in Devenv (`packaging/nix/`, `devenv.yaml`, `devenv.nix`, `devenv.lock`, one AGENTS.md sentence). The factory runs in `deckhand`'s `tmux`, inside `devenv shell` in `~/manyhands`. The agent reads it over `ssh -a deckhand@localhost`, writes tickets and comments from the owner's main checkout with a build of current main, and keeps the evidence in the execution ledger and evidence files on this Cycle's branch. Staged tickets, the journey 5 prompt change, a rate-limit rule (only if a limit shows) and the loop's retirement are their own tickets.

**Tech Stack:** Nix flakes and Devenv; `manyhands-cli` (factory, ticket, comment, item verbs); Claude Code and OpenCode; tmux; SSH.

**Spec:** [Cycle 08b design](2026-12-13-wave-07-cycle-08b-running-the-factory-design.md), under the [Cycle document](../Cycles/wave-07-cycle-08b-running-the-factory.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-13 (decision 18): revision 3 (Cycle document `156dbf3f`, design `b7662749`, plan `8835e894`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Named edit E-1 is approved (decision 19). Execution: inline, operated by the planning session with the owner (decision 20). Implementation: authorized, 2026-12-13 (decision 21). Nothing has been run yet. The Cycle document's revision history says what each revision changed.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, and authorized execution (decisions 18 to 21, 2026-12-13).

**Who does what.** The agent runs every step marked "agent". The owner runs every step marked "owner": `factory setup`, `factory login`, `factory run` (start and every restart) and `factory approve --digest`; every `merge_approved` (decision 16); the account's `git clone`s, `devenv shell`, `tmux` and `git pull`; the `kill -9` (decision 12); and a park's resolution in the factory clone (design R-1). The agent shows the owner the command and waits before `factory stop` (with or without `--now`) and `factory clear`, and runs them as `deckhand` only after the owner's OK (decision 1). Over SSH the agent otherwise runs only `factory check`, `factory status`, `factory follow`, `factory run --dry-run`, `factory approve` without a digest, the `agent` and `queue` reads, and read-only shell commands (`ls`, `cat`, `wc`, `grep`, `sed -n`, `readlink`, `command -v`, `--version`); and it writes `factory.toml` once the owner has seen it (decision 17).

**SSH.** `ssh -a -o UserKnownHostsFile=<scratch>/known_hosts_localhost -o StrictHostKeyChecking=yes deckhand@localhost '…'`, the known-hosts line made from `/etc/ssh/ssh_host_ed25519_key.pub` (design R-21). Factory verbs run as `cd ~/manyhands && devenv shell -- manyhands-cli --json factory <verb>`; the agent parses the last JSON object of the output.

**Approvals and publication.** The agent never sets `merge_approved`, never pushes except through Manyhands (`item sync`, `comment add`, and `ticket close` or `document promote` after the owner's go-ahead), and never dispatches native CI without the owner's approval for that run.

**Where.** This Cycle's ledger, evidence files and RFC amendments go on `manyhands/ticket/01M9N86QJSJ10BE2TRAESHVF84` in `.manyhands/worktrees/01M9N86QJSJ10BE2TRAESHVF84`. The three planning documents and the Wave document change only through `document save` from the main checkout. Each ticket the agent works in normal mode (Tasks 1, 13 and, if needed, 15) is worked in its own Manyhands worktree, reviewed by an independent reviewer and the owner, and closed with `ticket close`, with no GitHub pull request (design R-26). Never run Git in the factory directory or its clones, the owner's park resolution excepted (design R-24); the agent writes nothing there but `factory.toml` (decision 17), and the requests `factory stop` and `factory clear` record.

**The agent's CLI.** Ticket, comment and item writes use `target/debug/manyhands-cli` in the owner's main checkout, built from current main; it is rebuilt (`devenv shell -- cargo build --locked --bin manyhands-cli`) whenever main has changed `src/` and no factory run is building (design R-19).

**Cargo and memory.** Every Rust command is `devenv shell -- cargo … --locked`, one at a time on this machine, and none while a factory run is building: before any cargo command the agent reads `factory status` and waits for an idle factory or a reviewer's run. The after-merge suite runs with the factory stopped.

**Tests.** A ticket the agent works follows AGENTS.md's Testing Strategy and local test gate; between steps only the tests a step wrote or changed, by exact name. This Cycle's branch has no Rust, so it runs no gate of its own except `git merge-tree` (Task 18) and the after-merge suite (Task 17).

**Registry, data and the lock.** The agent never opens the factory's data directory except through the factory verbs over SSH, never runs `factory run` or `factory setup` from its own account (design R-15), runs no SSH read between a pin's `git pull` and the restart (design R-20), and resumes or abandons only operations its own request IDs name.

**Evidence.** Each event's raw output is captured when it happens into `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/` (`factory status --id --json`, `factory check --json`, `notices.log` lines, raw run-log excerpts), searched first for the patterns the design's "Evidence And Its Privacy" names and cut of any hit, then the task's ledger entry and its ticket comment name the files (design R-13). This Cycle's branch is public. Nothing simulated or fabricated is recorded as evidence.

**Staged tickets.** Every staged ticket does real, small work, names what it stages in its body, has the owner as assignee and a priority after the first four, and is filed only after the owner has seen its text (design R-8).

**Content.** Documents, tickets and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Main.** Merge `origin/main` into this Cycle's branch in Task 0, before Task 16 and before review-ready (never rebase), and check `git merge-tree --write-tree HEAD origin/main` at review-ready. The factory moves main often: `poll once` (with its own `--request-id`) before reading tickets.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

**Ticket checkpoints.** A comment on this ticket after each task, from the main checkout with `comment add` (which publishes the branch); each names the ledger's section and evidence files for the task.

## Review Focus

- **The owner's steps stay the owner's**, and no approval is the agent's. Every task.
- **Each journey's evidence is real, captured when it happened, and complete** against the PRD's text. Tasks 4 to 13.
- **The stable build builds, is pinned and Linux-only**, and the factory and its workers really run it. Tasks 1 to 3.
- **The loop's removal leaves no live reference** and touches no historical record. Task 14.

---

## File Map And Dependency Order

| What | Task | Where |
| --- | --- | --- |
| The execution ledger and evidence files | 0 onward | `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md` and `…-evidence/`, this Cycle's branch |
| The hub follow-up | 0 | a new ticket |
| `packaging/nix/source-filter.nix`, `packaging/nix/tests/source-filter.nix` (E-1), `devenv.yaml`, `devenv.nix`, `devenv.lock`, AGENTS.md (one sentence) | 1 | the prerequisite ticket's branch |
| `~/manyhands`, `factory.toml`, the factory directory | 2, 3 | the account |
| vh-yh1jn, vh-bctbr, vh-gpypt, vh-dbkt0 | 4 to 7 | their tickets, worked by the factory |
| S-1, S-2, S-3, S-4 | 8 to 12 | new staged tickets |
| One agent's prompt in `.manyhands/factory/agents/` | 13 | the journey 5 ticket |
| `scripts/ticket-loop`, the skill, `formats.md`, AGENTS.md, the operations reference | 14 | the loop's ticket, worked by the factory |
| A rate-limit rule in `src/factory/harness.rs` (only if a limit shows) | 15 | its own ticket |
| `docs/RFC/implementation-queues.md`; `docs/Waves/wave-07-implementation-queues.md` | 16 | this Cycle's branch; the Wave document |

Dependencies: Task 2 needs Task 1 merged; Task 3 needs Task 2; Tasks 4 to 7 need Task 3 (Tasks 5 to 7 run while the first wave is in flight); Task 8 needs Task 4; Tasks 9 to 12 need Task 8; Task 13 needs Task 4 and another agent's run going; Task 14 needs the first four closed; Task 17 follows the Cycle's last factory merge; Task 18 comes last.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1 (agent):** Confirm the precondition: the approvals, the execution method and the authorization are recorded in the Cycle document.
- [ ] **Step 2 (agent):** In this Cycle's worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge; publish with `item sync`.
- [ ] **Step 3 (agent):** Re-check every citation of the design's B-1 to B-20 at the merged HEAD, and that the four first tickets are open, unblocked, in no queue, with clean local worktrees and branches equal to the published ones.
- [ ] **Step 4 (agent):** File the hub follow-up with the Cycle document's obligations on it; record its ID on this ticket.
- [ ] **Step 5 (agent):** Create the ledger (sections Baseline, Corrections, Rulings, Setup, Runs, Journeys, Measurements, Findings, After-merge suite, Review and closure) and the evidence folder; commit and publish; set this ticket's status to `in_progress` (then `item sync`); add the Task 0 comment.

### Task 1: The Stable Build (design Part A)

- [ ] **Step 1 (agent):** Create the prerequisite ticket ("Fix the flake's source filter and pin a stable Manyhands build in Devenv for the factory"), with Part A in its body.
- [ ] **Step 2 (agent, test first):** In its worktree, add E-1's two cases to `packaging/nix/tests/source-filter.nix`; `nix build .#checks.x86_64-linux.source-policy` fails (red); fix `packaging/nix/source-filter.nix`; the check passes; `nix build .#manyhands-cli --print-out-paths` succeeds (U-2; no factory is running yet). Commit and publish; record `<fix>` and the store path.
- [ ] **Step 3 (agent):** Add the `manyhands` input at `github:vhodges/manyhands/<fix>` to `devenv.yaml`, the Linux-only package to `devenv.nix` and the sentence to AGENTS.md; `devenv update manyhands`; check that `devenv.lock`'s diff is that input and its flake's `nixpkgs` and nothing else; commit.
- [ ] **Step 4 (agent):** Part A step 3's checks: the last line of `devenv shell -- sh -c 'readlink -f "$(command -v manyhands-cli)"'` is Step 2's store path; `devenv shell -- cargo check --all-features --locked` passes. Record them.
- [ ] **Step 5 (agent):** Publish; an independent reviewer reads the diff; set the ticket review-ready with a comment giving the checks and that no Rust changed.
- [ ] **Step 6 (owner):** Review and approve. **(agent)** On the go-ahead, set its status `done` and `ticket close` it (prepare, show, confirm). Record the merge. Ticket comment on this Cycle.

### Task 2: The Account's Checkout And Devenv (design Part B)

- [ ] **Step 1 (owner):** As `deckhand`, entered with `ssh -a` or `sudo -iu deckhand`: `git clone git@github.com:vhodges/manyhands.git ~/manyhands` (GitHub's host key checked against its published fingerprints), `cd ~/manyhands`, `tmux new -s factory`, and `devenv shell` inside it.
- [ ] **Step 2 (agent, over SSH):** In the checkout's shell: `manyhands-cli` resolves to the pin's store path; `claude --version`; `opencode --version` (2.2.1); `command -v bwrap pasta ip devenv` resolve under `/nix/store` or `/run/current-system`; `factory check` before setup (sandbox rows `ok`, setup rows `skipped`). Record the first shell's build time (U-1). Ticket comment.

### Task 3: `factory.toml`, Setup, Logins And Approval (design Parts C and D)

- [ ] **Step 1 (owner):** `manyhands-cli factory setup` once: it makes the private factory directory and a commented `factory.toml`, and stops at `invalid_configuration`.
- [ ] **Step 2 (agent):** Show the owner Part C's `factory.toml` (worker names, R-6; timeout, R-3; operator, decision 13); on their OK, write it over SSH, keeping the file's mode; copy it to the evidence folder.
- [ ] **Step 3 (owner):** `factory setup --key ~/.ssh/id_ed25519`; run the `git clone` it prints; `factory setup` again (and once more on `discovery_pending`), approving `github.com`'s key and confirming the CI rule.
- [ ] **Step 4 (owner):** `factory login --harness claude` (a token from `claude setup-token`) and `factory login --harness opencode` (device code). **(agent)** Record the OpenCode sign-in time.
- [ ] **Step 5 (agent):** `factory approve` (the list): exactly the four definition files on main, four digests; give the owner the four commands. **(owner)** `factory approve --digest <digest>` for each.
- [ ] **Step 6 (agent):** `factory check --json`: every row K-3 names; if `harness:claude` is not found, stop and ask the owner (Part D). Capture it. Ledger Setup; ticket comment.

### Task 4: Journey 1 On vh-yh1jn (design Part E, steps 1 to 5)

- [ ] **Step 1 (agent):** Save vh-yh1jn's `queue` `implementation`, `priority` 1 and `assignee` `Vince Hodges <vince@imbas.ca>`; `item sync`; `factory run --dry-run` names it.
- [ ] **Step 2 (owner):** Start `manyhands-cli factory run` in the account's `tmux`.
- [ ] **Step 3 (agent):** Follow each run (`factory status --id`, the raw log); capture per run the worker record (and `ticket show` in the owner's clone after `poll once`), end, outcome, guard answer, published commits, events and notices with recipients; read the first runs' raw logs for Cycle 08's U-2 to U-4 and Cycle 07b's items (Part G).
- [ ] **Step 4 (agent):** At `review_passed`, give the owner the reviewer's comment. **(owner)** Read it, set `merge_approved` and publish it.
- [ ] **Step 5 (agent):** Follow the closer's run and the dispatcher's close; `poll once`; capture the close commit on main and the `closed` event. Ledger Runs and Journeys (1); ticket comment.

### Task 5: The First Wave, And Journey 7's Conflict (design Parts E and F)

- [ ] **Step 1 (agent):** Save vh-bctbr (`priority` 2), vh-gpypt (3) and vh-dbkt0 (4), each with `queue` and the owner as `assignee`; `item sync` each; record the order the implementer takes them.
- [ ] **Step 2 (agent):** While vh-gpypt's first implementer run is going and its worker record is published, `poll once`, then save vh-gpypt's `type` (the value the owner picks) and publish it (R-9). Capture the park, its reason and path, the notices, and another ticket's runs going on.
- [ ] **Step 3 (owner):** Resolve the park in the factory clone's ticket worktree with Part F's commands. **(agent)** Show `factory clear --id <vh-gpypt's ULID>`; on the owner's OK, run it; capture the clear's publication.
- [ ] **Step 4 (agent and owner):** vh-bctbr and vh-gpypt each reach `review_passed`; the owner approves; the closer and the dispatcher close them. Record journey 1 for each and any reviewer `changes_requested` (journey 2's first half). Ticket comment.

### Task 6: Journey 7's Stop And Stuck Mark (design Part F)

- [ ] **Step 1 (agent):** When vh-dbkt0's run is the only live run (at `started` or `running`) and its raw log shows a commit, show `factory stop --now`; on the owner's OK re-read `factory status`, and run it only if that still holds. **(owner)** Restart `factory run`. Capture: the run's `stopped` end, its commits on the published branch (nothing lost), the drain before exit.
- [ ] **Step 2 (agent and owner):** The same on vh-dbkt0's next run: the ticket is marked stuck (`no_commits`); capture the `stuck` event and notices; show `factory clear`, run it on the OK. If runs end without a commit on their own first, use those (R-10).
- [ ] **Step 3 (agent and owner):** vh-dbkt0 reaches `review_passed`, is approved by the owner and closed. Ticket comment.

### Task 7: Journey 7's Abrupt End (decision 12)

- [ ] **Step 1 (agent):** Tell the owner when a run is the only unended run of any kind and no clear is pending. **(owner)** Check that with `factory status` just before, find the dispatcher's process (`pgrep -a -u deckhand -f 'manyhands-cli.* factory run'`, not a sandbox's `/run/manyhands/bin/manyhands-cli`), `kill -9` it, then restart `factory run`.
- [ ] **Step 2 (agent):** Capture what the restart found (the run's sandbox and harness, U-3), the `interrupted` path, and that the run's work was checked before anything of it was published. Ticket comment.

### Task 8: The Staged Tickets

- [ ] **Step 1 (agent):** Draft S-1 (two renderings of one human output, the owner to choose; journey 3), S-2 (a test in another file pinning that output as it is; journey 2), S-3 (a small documentation fix, the owner's authorization for one guard test, and the request to move the ticket to the queue `docs` when done; journey 4) and S-4 (run the fast tier in the worker and report; decision 15), each naming what it stages, with the owner as assignee and priorities 5 to 8.
- [ ] **Step 2 (owner):** Read them. **(agent)** On the OK, file them; queue S-1 and S-2 first.

### Task 9: Journeys 3 And 2 (S-1, S-2)

- [ ] **Step 1 (agent):** Capture S-1's implementer question, `waiting`, the notice to the assignee. **(owner)** Answer in a comment and publish. **(agent)** Capture the next run.
- [ ] **Step 2 (owner):** When S-1 and S-2 are both at `review_passed`, approve both. **(agent)** Check that the closer takes S-1 first (if S-2 closes first, tell the owner before S-1's close, design Part F); capture: S-1 closed; S-2's closer, after a clean merge of main, finding its own test failing, its note and `changes_requested`; the implementer's fix; a second review; the owner's new approval; the close. Ticket comment.

### Task 10: Journey 4 (S-3)

- [ ] **Step 1 (agent):** Queue S-3. Capture the guard's refusal (rule, subject, reason), that nothing was published, the flag, the notices to the assignee and the operator, and that no worker takes it; or, if the agent declines, its run and comment (decision 11).
- [ ] **Step 2 (owner, if refused):** Remove the move request from S-3's body and publish. **(agent)** Show `factory clear`; run it on the OK; S-3 goes on to closure like any ticket. Ticket comment.

### Task 11: The Fast Tier In A Worker (S-4)

- [ ] **Step 1 (agent):** Queue S-4 when no other implementer work is waiting. Capture its run and its report; file each worker-only failure as a finding. Ticket comment.

### Task 12: Journey 2's Reviewer Half, If Needed

- [ ] **Step 1 (agent):** If no reviewer `changes_requested` has happened on its own by now, ask the owner to add a real requirement in a published comment while one ticket's implementer is in its last run, so that the reviewer finds it unmet (R-12); capture the reviewer's `changes_requested` and the implementer's return. Ticket comment.

### Task 13: Journey 5 (design Part F, R-11)

- [ ] **Step 1 (agent):** Choose, with the owner, one agent's prompt change that the runs motivated; create its ticket; work it in normal mode in its own worktree (and `src/factory/project_tests.rs` only if a pinned sentence changes, which the ticket then names for the owner's approval); an independent review; review-ready.
- [ ] **Step 2 (owner):** Approve. **(agent)** On the go-ahead, `ticket close` it while another agent has a run going.
- [ ] **Step 3 (agent):** Capture the factory pulling it: that agent paused with its reason, the operator's notice, the other agent's run going on; give the owner the digest from `factory approve`. **(owner)** `factory approve --digest`. **(agent)** Capture the agent's next run with the new prompt. Ticket comment.

### Task 14: Retiring The Loop (design Part H)

- [ ] **Step 1 (agent):** With the four first tickets closed, draft the loop's ticket from Part H; show it to the owner; file and queue it.
- [ ] **Step 2 (agent and owner):** Follow its runs; at `review_passed` the owner reads the reviewer's comment and approves; the closer and the dispatcher close it.
- [ ] **Step 3 (agent):** On main, check that `scripts/ticket-loop` is gone and that `grep -rniE "ticket-loop|MANYHANDS_LOOP|loop mode|loop-friendly|sandbox loop|run repeatedly in a loop" AGENTS.md .agents/skills` finds nothing; record. Tell the owner that `~/work/src/manyhands-loop` and its cache and harness folders are theirs to delete. Ticket comment.

### Task 15: Measurements, The Other Tickets And The Follow-Ups (design Parts G and I)

- [ ] **Step 1 (agent):** Complete the ledger's Measurements section from every run, each row with its runs and evidence files.
- [ ] **Step 2 (agent):** If a usage limit ended a Claude run: a ticket for the rule (Part G), worked in normal mode, test first, reviewed and approved, and its pin moved in the same ticket; before it is closed, the factory is stopped and has exited; then the close, the owner's pull and restart (design Part B, R-20). Otherwise add Cycle 07b's U-2 to the hub follow-up.
- [ ] **Step 3 (agent):** Comment on vh-0ry0a (proposed closure, RFC decision 18) and vh-0tcrp (Part I); ask the owner about vh-0ry0a.
- [ ] **Step 4 (agent):** File each finding not fixed (the skill's two sentences on Git in the factory's clones among them); add journey 4 to the follow-up if decision 11 left it there; list the IDs in the ledger. Ticket comment.

### Task 16: The Amendments (design D-1 to D-4)

- [ ] **Step 1 (agent):** Merge `origin/main` into this Cycle's branch.
- [ ] **Step 2 (agent):** D-1, D-2 and D-3 in the RFC, dated, on this Cycle's branch, leaving the Definitions code blocks alone; commit and publish.
- [ ] **Step 3 (agent):** D-4's split box and "Related tickets" line in the Wave 07 document with `document save`; its "Reviewed and closed" box waits for Task 18.

### Task 17: The After-Merge Suite (decision 14)

- [ ] **Step 1 (agent):** After the Cycle's last factory merge, show the owner `factory stop`; on their OK run it; wait until the dispatcher has exited; `poll once`; update the main checkout.
- [ ] **Step 2 (agent):** Run the full suite there, `devenv shell -- cargo test --all-features --locked --no-fail-fast` (the fast tier, every SSH-harness target, the `repository::local_sync::` tests, `editor_feasibility` and the doctests), the known load failures rerun alone by exact name; record it in the ledger.
- [ ] **Step 3 (agent):** Ask the owner whether to dispatch native CI on main, and whether to restart the factory (R-25). Ticket comment.

### Task 18: Evidence Review, Review-Ready, Closure

- [ ] **Step 1 (agent):** Dispatch one independent reviewer on the most capable model with the ledger, the evidence folder, the Cycle document's acceptance table, read access to main and the tickets, and the same read-only SSH: every claim checked against its source. Apply its findings; record them in the Review Record.
- [ ] **Step 2 (agent):** Fill the Cycle document's acceptance table with `document save`; merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean.
- [ ] **Step 3 (agent):** Set this ticket's status to `review` (then `item sync`); add the review-ready comment.
- [ ] **Step 4 (owner):** Approve. **(agent)** On the go-ahead: status `done`, `ticket close` (prepare, show, confirm); tick the Wave document's "Reviewed and closed" box; promote the three documents and the Wave document with the owner.

## Plan Self-Review

| Item | Task |
| --- | --- |
| K-1, A1, decisions 9 and 10, design E-1, R-16, R-18, R-19, R-26, design U-2 | 1, 2 |
| K-2, K-3, A2, decisions 1, 2, 13 and 17, design R-1, R-3 to R-6, R-21, design U-1, U-5 | 2, 3 |
| K-4, A3, decisions 5 and 16 | 4, 5, 6 |
| A9 (journey 7), decision 12, design R-9, R-10, R-24, design U-3 | 5, 6, 7 |
| A4, A5 (journeys 2 and 3), design R-12, R-22 | 5, 9, 12 |
| A6 (journey 4), decision 11 | 10 |
| A7 (journey 5), design R-11 | 13 |
| A8 (journey 6), decision 3 | 0 (the follow-up), 16 |
| K-5, decision 4, design R-8 | 8 |
| K-6, A10, decisions 6 and 15, design R-14, design U-4, U-6 | 4, 11, 15 |
| K-7, A11, decision 7, design R-23 | 14 |
| K-8, A12 | 0, 15 |
| K-9, A13, decision 14, design R-25 | 17 |
| K-10, A14 | 16 |
| A15, A16, design R-13 | 18 |
| decision 8 | 3 (no `notify`), every task (notices read over SSH) |
| design R-2 | 3 (no `tun` in `factory.toml`) |
| design R-7, R-20 | any task whose run shows a defect; 15 |
| design R-15 | every task |
