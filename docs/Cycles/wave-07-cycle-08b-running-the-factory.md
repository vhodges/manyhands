---
id: 01M9QK1TV23VAFTNN203FP6AAA
title: 'Wave 07 Cycle 08b: Running This Project''s Factory, The Journeys And Retiring The Loop'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08b: Running This Project's Factory, The Journeys And Retiring The Loop

Ticket: vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`), branch `manyhands/ticket/01M9N86QJSJ10BE2TRAESHVF84`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 08b design](../plans/2026-12-13-wave-07-cycle-08b-running-the-factory-design.md). Plan: [Cycle 08b implementation plan](../plans/2026-12-13-wave-07-cycle-08b-running-the-factory-implementation.md). Predecessor: Cycle 08, vh-pv168 (`01M91AMDW6D69V6X1Z3MVZVDBR`), merged at `9bddbe1a`.

Status: **approved**, 2026-12-13 (decision 18): revision 3 (Cycle document `156dbf3f`, design `b7662749`, plan `8835e894`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Named edit E-1 is approved (decision 19). Execution: inline, operated by the planning session with the owner (decision 20). Implementation: authorized, 2026-12-13 (decision 21). Nothing has been run yet.

Revision history:

- Revision 1 (Cycle document `41a89825`, design `8109a7ff`, plan `e57b793a`): first draft, after the owner's decisions 1 to 10.
- Revision 2: two independent reviews of revision 1 (source and feasibility: 3 Blocking, 8 Important, 11 Minor; contract, consistency and completeness: 3 Blocking, 16 Important, 16 Minor, 11 owner questions), each finding checked against the source before it was applied, and the owner's decisions 11 to 17. The flake does not build `manyhands-cli` (its source filter leaves out the JSON the CLI compiles in), so the stable build's ticket fixes the filter first (K-1); OpenCode stays the system's 2.2.1 (the pinned `nixpkgs-unstable` holds 1.18.34; R-17 withdrawn); journey 2's closer half is a check that fails after a clean merge, since a conflict parks the ticket before the closer runs and voids the approval (R-22); journey 4 (decision 11), journey 7's restart (decision 12), the operator's identity (decision 13), the after-merge suite (decision 14), the fast tier in a worker (decision 15), approvals (decision 16) and `factory.toml` (decision 17); assignees, the readiness rows, raw logs as the measurements' source, the stops' timing, the park's resolution, the pin's update order, SSH hygiene, the agent's own CLI build, evidence captured as files, and the plan split into smaller tasks.
- Revision 2 (Cycle document `b4b3033e`, design `14d497db`, plan `4aafe3ca`).
- Revision 3: a scoped re-review of revision 2 (0 Blocking, 3 Important, 10 Minor; round 1's Blocking and Important findings resolved in substance, three partly), each finding checked against the source before it was applied. `factory stop --now` ends runs at `started` as well as `running`, so a stop waits for the target to be the only live run, re-checked after the owner's OK, and the `kill -9` for the only unended run with no clear pending, with the dispatcher's process named; the pin's ticket is closed only after the factory has stopped and exited; S-1 must close before S-2; the after-merge suite is the whole `cargo test`; the loop search no longer matches the recovery skill's "in a loop"; vh-gpypt's type is `defect`; Part D's fallback goes to the owner (decision 10); the evidence's secret patterns; the agent rebuilds its CLI whenever main changes `src/`. Not independently reviewed.
- Revision 3 (`156dbf3f`, `b7662749`, `8835e894`) was approved by the owner (decision 18), with named edit E-1 (decision 19), the execution method (decision 20) and implementation authorized (decision 21).
- Revision 4: the approval's edits only: decisions 18 to 21 and the status lines. Not independently reviewed.

## Purpose And Authority

This is the twelfth and last Cycle of Wave 07. Cycles 01 to 08 built the factory and landed this project's definitions, factory mode and the `manyhands-factory` skill (Cycle 08 merged at `9bddbe1a`). Nothing has run on a real ticket yet. This Cycle runs this project's factory for real: it fixes the repository's flake so that it builds the CLI and pins that build in Devenv for the factory (decisions 9 and 10), sets the factory up under its own account, signs the harnesses in, approves the definitions, works this project's tickets from a queue to closure, demonstrates the PRD's journeys with real harnesses (the hub excepted, decision 3), takes Cycle 07b's open measurements and settles Cycle 08's unverified items, has the factory itself retire `scripts/ticket-loop` and loop mode (decision 7), and proposes closing vh-0ry0a.

Most of the work is operation, not code. The repository changes are small and land on main through their own tickets, because the factory reads its definitions and skills only from the published main and runs only the build it is given (design B-1, B-2). This Cycle's own branch carries the execution ledger with the evidence and the amendments.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), as Cycles 03 to 08 amend it: decisions 9, 16, 17 and 18; sections "The dispatcher", "The guard" (rule 4), "The approval check", "Workers", "Safety rails, notices and operating commands", "Conflicts and parked tickets", "Skills and documents", "Related tickets", "Suggested Cycles" (Cycle 08b) and "Required evidence".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-FIELD-001` to `MH-FIELD-004`, `MH-FACTORY-002`, `MH-WORKFLOW-001` to `MH-WORKFLOW-003`, `MH-AGENT-002` to `MH-AGENT-004`, `MH-DISPATCH-003`, `MH-DISPATCH-005`, `MH-DISPATCH-006`, `MH-OPS-001`, `MH-OPS-002`, `MH-TRUST-001`, `MH-TRUST-002`, the End-to-End Acceptance Journeys and the Success Evaluation.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy, its local test gate, "Native CI" and "Factory workers".
5. Cycle 08's document (`01M9N9C2WCV8P1SW6ZHKQJKYV5`): its obligations on this Cycle, its design's unverified items U-2 to U-5 and rulings R-12 and R-13, and its decisions 1, 2, 4, 5, 8, 10, 11 and 17; Cycle 07b's document (`01M9JY3DV8BSM0BKMG35XHZYMT`): its U-2, its decisions 15 and 21, its obligations on Cycle 08 and the `rate_limit_event` rule it left open; Cycle 06's decision 4 (worker names).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 08 |
| Ticket branch holds current main | `origin/main` `e70c5f73` merged into the branch as `d858f494` on 2026-12-13 (merged, not rebased; published). Task 0 merges main again |
| Dependencies | Cycle 08, closed and merged at `9bddbe1a`; its documents promoted (main `e70c5f73`) |
| This project's definitions on main | `.manyhands/factory/workflow.toml` and `agents/{implementer,reviewer,closer}.md`, never approved on any machine |
| The repository's flake | does not build `manyhands-cli` at main: `packaging/nix/source-filter.nix:37` admits only `.rs` files under `src/`, and the CLI compiles in two JSON catalogs (`src/repository/context_retirement/historical.rs:26`, `:32`); the desktop package also misses `src/desktop/brand/manyhands.png` (`src/desktop/assets.rs:90`) (design B-12) |
| The factory's account | `deckhand` on the planning machine (uid 1002, home 0700, not in Nix's `trusted-users`), made by the owner on 2026-12-12 (Cycle 08's decision 2); its key `~/.ssh/id_ed25519` has no passphrase and is an account key of the owner's `vhodges` GitHub account (decision 2); reachable from the owner's account as `ssh deckhand@localhost` (decision 1) |
| The account's tools | on its `PATH`: `devenv`, `opencode` (2.2.1), `git`, `ip`, `tmux`, all from `/run/current-system/sw/bin`; not `manyhands-cli`, `claude`, `bwrap` or `pasta`. This repository's Devenv shell has `claude-code` (2.1.291), `bubblewrap`, `passt` and `iproute2` (`devenv.nix:36-42`) |
| Git host | `vhodges/manyhands` on GitHub, public, no branch protection; its two workflows run only by hand (`workflow_dispatch`), so setup's CI rule can be confirmed |
| Parallel work | none planned on the files this Cycle's tickets touch. vh-bd835 (a cgroup per sandbox) is open: one worker per agent (R-4) |
| Dependents | the hub follow-up (decision 3), filed in Task 0 |

## Scope

1. **A stable Manyhands build for the factory** (K-1; decisions 9 and 10): the flake's source filter fixed so that it builds the CLI, and the flake added as a Devenv input pinned to that published fix, its `manyhands-cli` on the Devenv shell's `PATH` on Linux, in one prerequisite ticket merged before setup.
2. **The factory set up under `deckhand`** (K-2, K-3; Cycle 08's obligation 1): its own checkout of main for Devenv, `factory.toml` (decisions 13 and 17), `factory setup --key`, the harness logins, `factory approve --digest` of this project's four definition files, `factory check` with every row this Cycle needs `ok`.
3. **This project's tickets from a queue to closure** (K-4; decision 5): vh-yh1jn, vh-bctbr, vh-gpypt and vh-dbkt0, journey 1, each with a queue, a priority and an assignee.
4. **The journeys** (K-5; decisions 4, 11 and 12): 2, 3, 4, 5 and 7 with real harnesses, staged on real tickets where they do not happen on their own. Journey 6 is deferred (decision 3).
5. **The measurements** (K-6; decisions 6 and 15): Cycle 08's design U-2 to U-5 and its obligation 2 (the fast tier in a worker); Cycle 07b's U-2, the `rate_limit_event` rule, whether each harness's events and patterns match what it prints, its decision 15, and how long an exported ChatGPT login lasts.
6. **Retiring the loop through the factory** (K-7; decision 7; Cycle 08's obligation 4).
7. **The other tickets** (K-8): vh-0ry0a proposed for closure (RFC decision 18), vh-0tcrp checked, Cycle 08's obligation 5 carried, the findings filed.
8. **The after-merge suite and the amendments** (K-9, K-10; decision 14).

## Explicit Exclusions And Downstream Obligations

Not this Cycle's: the hub journey and its second repository, generic prompts and `serves` (decision 3; Cycle 08's obligation 3); a cgroup per sandbox (vh-bd835); closing inherited descriptors (vh-vcc7m); abandoning a stopped factory close (vh-2twr9); the guard's limit for a ticket on the primary (vh-a094c); the Codex harness (Cycle 07b's decision 21: the owner does not use it); pinning OpenCode (R-17, withdrawn); any change to the factory's code unless a real run shows a defect that blocks it (R-7).

**Obligations on the hub follow-up** (filed in Task 0, decision 3):

1. Choose the hub and the second repository; give the second repository a `.manyhands/config.toml` with a publication remote, and its own instructions for factory workers.
2. Make the prompts serve a repository that has no `.agents/skills/working-on-a-ticket/SKILL.md` (Cycle 08's R-12 and obligation 3), editing `src/factory/project_tests.rs`'s pins of the prompts' path and of `serves` being empty (`:102`, `:197-198`).
3. Add `serves` to `workflow.toml`; approve the changed definitions with `factory approve --digest`; demonstrate journey 6 with real harnesses, which completes the PRD's Success Evaluation and the RFC's required evidence.
4. Carry Cycle 08's obligation 5 (revisit its R-13, that factory mode files no tickets, once a real run shows a worker's `ticket create` passing the guard): factory mode forbids `ticket create`, so no run of this Cycle can show it.
5. If this Cycle leaves them open: Cycle 07b's U-2 (decision 6), and journey 4 (decision 11).

## Departures From The RFC And The Ticket

1. **No `tun`.** The ticket's scope and Cycle 08's note on it of 2026-12-12 still name `tun = true`; Cycle 08's decision 17 withdrew it, and `factory.toml` would refuse the key (`src/factory/config.rs:1091-1115` has no `tun`).
2. **The hub journey is deferred** (decision 3). The RFC's required evidence asks for "one hub serving two repositories" and the PRD's Success Evaluation for "at least one hub serving more than one repository"; this Cycle demonstrates every other journey and leaves the hub, with Cycle 08's obligation 3, to a follow-up ticket. The Wave's success evaluation stays open on that clause until the follow-up closes.
3. **A prerequisite ticket for a stable build** (decision 9), which the ticket's scope did not name; it also fixes the flake's source filter, without which no stable build exists.
4. **The factory's tools come from Devenv and the system** (decision 10). Cycle 08's decision 2 had the owner set the account up from the laptop's flake; the account stays the flake's, and the dispatcher runs inside `devenv shell` in the account's own checkout, which supplies `manyhands-cli`, `claude`, `bwrap`, `pasta` and `ip`; `opencode` and `devenv` stay the system's.
5. **The factory retires the loop** (decision 7). The RFC says the script and loop mode are removed once this project's tickets run through the factory; the removal is itself such a ticket, worked by the factory, rather than an edit on this Cycle's branch.
6. **No notify command** (decision 8). The ticket's scope and Cycle 08's obligation 1 list "the notify command" in `factory.toml`; notices go to the factory's log instead.
7. **No `home_sources`** (R-5). Cycle 07b's obligation on Cycle 08 and Cycle 08's obligation 1 ask that `factory.toml` name the `home_sources` its workers need; they need none (the account's home holds no harness settings, and the skills and AGENTS.md come from the worktree), so it names none.

## Required Contract

K-1. **The stable build** (decisions 9 and 10). One prerequisite ticket, worked by the agent in normal mode: first, `packaging/nix/source-filter.nix` admits the non-Rust files the code compiles in (`src/**/*.json`, and for the desktop `src/desktop/brand/*.png`), with cases added to `packaging/nix/tests/source-filter.nix`, and the flake builds `manyhands-cli`; that commit is published on the ticket's branch; then `devenv.yaml` adds this repository's flake as an input pinned by revision to that published commit, `devenv.nix` adds its `manyhands-cli` package to the packages on Linux only (`flake.nix:10`), `devenv.lock` is committed, and AGENTS.md says in one sentence that in the Devenv shell `manyhands-cli` is the pinned build the factory account runs, and that work on this machine's own registry uses a build of current main. Moving the factory to a newer build is a person's change to the pin, reviewed and merged like any other (design Part B gives the order).

K-2. **`factory.toml`** (design Part C; decisions 13 and 17): `operator` `Vince Hodges <vince+factory@imbas.ca>`, an identity of its own so that a person's notices and the operator's are told apart; no `notify` (decision 8); `run_timeout_minutes = 360` (R-3); `nix_daemon = true`; one `[[repository]]`, `manyhands`, at `git@github.com:vhodges/manyhands.git`; one worker for each of `implementer`, `reviewer` and `closer`, named without spaces (R-4, R-6); no `sandbox_paths`; no `home_sources` (R-5); no `tun`. The agent writes it over SSH after the owner has seen it (decision 17).

K-3. **Set up and ready** (Cycle 08's obligation 1). Under `deckhand`, from inside the Devenv shell of its own checkout: `factory setup --key ~/.ssh/id_ed25519` with the host and the CI rule approved at its terminal; `factory login` for `claude` and `opencode`; `factory approve --digest` of exactly the four definition files on main; `factory check` with every sandbox row `ok`, `nix_daemon` `ok` because the daemon does not trust the account, `harness:claude`, `login:claude`, `harness:opencode`, `login:opencode` and `key` `ok`, and `definitions:manyhands` `ok` and served by all three agents with no agent paused; `factory run --dry-run` names the first ticket. The steps at `deckhand`'s terminal are the owner's (Cycle 08's decision 11; R-1).

K-4. **Journey 1, from queue to closure** (decision 5). Each of vh-yh1jn, vh-bctbr, vh-gpypt and vh-dbkt0 is given a queue (`implementation`), a priority and an assignee (the owner, `Vince Hodges <vince@imbas.ca>`) by a person and published; taken by the implementer in priority order, its worker record seen from the owner's clone; reviewed by the reviewer (one comment with notes and evidence, `review_passed`, the assignee notified); approved by the owner alone (`merge_approved`, decision 16); merged and checked by the closer (`merge_ready`); and closed by the dispatcher, which merges it into main and publishes.

K-5. **The other journeys** (decisions 4, 11 and 12; design Part F). Journeys 2, 3, 5 and 7 are each shown by real runs of the real harnesses: on this project's tickets when the event happens on its own, otherwise on a staged ticket that does real work and says in its body what it stages (R-8). Journey 4 is shown if a real agent, given the owner's explicit authorization in a staged ticket, makes the change the guard refuses; otherwise it is recorded as not shown with a real harness and carried to the follow-up (decision 11). Journey 7's restart includes one abrupt end of the dispatcher during a run (decision 12). Journey 6 is deferred (decision 3).

K-6. **The measurements** (decisions 6 and 15; design Part G). From the runs' raw logs (`<factory>/logs/run-<n>.log`), the factory's events and records, and the tickets: Devenv in a worker; the model names under the factory's logins; whether each harness read the files its prompt names; which fast-tier tests a worker passes, skips or fails, from one staged run of the whole fast tier in a worker (decision 15); every `rate_limit_event` line Claude prints, and whether a usage limit ends a run with status 0 (Cycle 07b's U-2); whether each harness's error events and rate-limit patterns match what it prints; any forged error event (Cycle 07b's decision 15); the hours from `factory login --harness opencode` to the first OpenCode run that fails for its login (Cycle 07b's decision 21). A rate-limit rule from `rate_limit_event` is written only against a real line that ended a run (decision 6). Codex is not measured.

K-7. **The loop retired by the factory** (decision 7; Cycle 08's obligation 4). After the first four tickets have closed through the factory, a ticket is filed and queued that removes `scripts/ticket-loop`, the working-on-a-ticket skill's loop mode (its section, its loop sentences and its description's loop phrase) and `references/formats.md`'s loop-only sections, the loop's box from AGENTS.md's sandbox-test sentence (`AGENTS.md:27`), the loop sentence of AGENTS.md's Dogfooding Workflow exception (`:195-196`, R-23), and the operations reference's loop exception (`.agents/skills/implementing-a-cycle/references/manyhands-operations.md:35-37`); historical documents stay. The factory implements it, with AGENTS.md's checks for factory workers, reviews it and, after the owner's approval, closes it.

K-8. **The other tickets.** vh-0ry0a gets a comment proposing its closure as superseded for factory agents (RFC decision 18), and the owner decides; vh-0tcrp gets a comment saying whether the factory needed anything more of it; Cycle 08's obligation 5 goes to the follow-up; every finding of the runs and of this planning that this Cycle does not fix is filed as a ticket.

K-9. **The after-merge suite** (decision 14). After the Cycle's last factory merge, with the factory stopped, the agent runs the full suite once on main from the owner's checkout under Devenv, `cargo test --all-features --locked --no-fail-fast`: the fast tier, every SSH-harness target, the `repository::local_sync::` tests, `editor_feasibility` and the doctests (the known load failures rerun alone). Any merged ticket that changed `src/factory/` or the CLI's factory, agent or queue verbs also has the real-sandbox tests run outside the factory before its approval (AGENTS.md, "Factory workers"). Native CI is dispatched only with the owner's approval.

K-10. **Amendments** (design D-1 to D-4): the RFC's "Required evidence", "Skills and documents" and "Suggested Cycles" (Cycle 08b's sentence), and the Wave 07 document's Cycle 08b section and "Related tickets". The RFC's Definitions code blocks, which tests read, are left as they are.

## Acceptance And Exit Evidence

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1 | the filter's policy test and the flake's `manyhands-cli` build at the fix commit (`nix build` succeeds); in the main checkout's and the account's Devenv shells, `readlink -f "$(command -v manyhands-cli)"` equals the build's store path; `devenv.nix` adds it only under `isLinux`; the AGENTS.md sentence; the ticket closed by `ticket close` | |
| A2 | K-2, K-3 | `factory.toml` as written (evidence file); `factory approve` listing the four files and the owner's `--digest` for each; `factory check --json` with the rows of K-3; `factory run --dry-run` | |
| A3 | K-4 | for each of the four tickets: its queue, priority and assignee as published; the order the implementer took them; the worker record as `ticket show` reads it in the owner's clone; its statuses in order, runs and workers; the reviewer's comment; the person notice to the assignee in `notices.log`; the owner's approval commit; the closer's `merge_ready`; the dispatcher's close commit on main and its `closed` event | |
| A4 | Journey 2 | a reviewer's `changes_requested` and the implementer's return; after the owner approves S-1 and S-2 together, the second's closer finding a failing check after a clean merge of main, its note and `changes_requested`; the implementer's fix; a second review and a new approval before the close (the approval check's rule, design B-10) | |
| A5 | Journey 3 | an implementer's question and `waiting`; the person notice to the ticket's assignee; the owner's published answer; the implementer's next run | |
| A6 | Journey 4 | a run refused by the guard with the rule, subject and reason; nothing published from it; the flag; the notices to the assignee and to the operator; no run on the ticket until `factory clear`; or, if the agent declines, its run and comment, and the follow-up's ID (decision 11) | |
| A7 | Journey 5 | a person's change to one agent's prompt merged on main; that agent paused with its reason and the operator notified, while another agent runs; `factory approve --digest`; the agent's next run with the new prompt | |
| A8 | Journey 6 | deferred (decision 3); the follow-up ticket's ID | |
| A9 | Journey 7 | a park after a person's conflicting edit, its notices, another ticket's runs going on meanwhile, the owner's resolution and `factory clear`; two `factory stop --now`, each with the stopped run's committed work checked and published and nothing lost, then the stuck mark, its notices and its clear; the dispatcher ended abruptly during a run, restarted, and the interrupted run checked before anything of it was published (decision 12) | |
| A10 | K-6 | the ledger's Measurements section and the evidence files, each item with its runs and log lines (tokens checked absent); the staged fast-tier run's report (decision 15) | |
| A11 | K-7 | the loop-retirement ticket's runs, review, approval and close by the dispatcher; on main, `scripts/ticket-loop` absent and a case-insensitive search for the loop's phrases empty in AGENTS.md and `.agents/skills` | |
| A12 | K-8 | the comments on vh-0ry0a and vh-0tcrp; the follow-up's obligations; the findings' ticket IDs | |
| A13 | K-9 | the full suite on main after the last merge, factory stopped; the owner's answer on native CI | |
| A14 | K-10 | the amendments' diffs | |
| A15 | Review | an independent review of the evidence on the most capable model, which checks each claim in the ledger against main's commits, the tickets' comments, the evidence files and, by the same read-only SSH, the factory's records; `git merge-tree --write-tree HEAD origin/main` clean | |
| A16 | Closure | the owner's approval; status `done`; `ticket close`; the Wave document's boxes ticked after the close | |

## Product-Owner Decisions

1. **The agent reaches the factory over SSH as `deckhand`** (2026-12-13). The owner authorized their own key for `deckhand`, so the agent runs `ssh -a deckhand@localhost` through the owner's ssh-agent, with the host key read from the machine's own `/etc/ssh` public key. Through it the agent does what Cycle 08's decision 11 allows an agent: the reads alone, and `factory stop` and `factory clear` only after showing the owner and waiting; `factory setup`, `factory login`, `factory run` and `factory approve --digest` stay the owner's. Rejected: the owner relaying output, and a second Claude Code session as `deckhand`.
2. **`deckhand`'s key is on the owner's `vhodges` GitHub account** (2026-12-13): it pushes as `vhodges` and reaches every repository that account can push to; no collaborator is added.
3. **The hub journey waits for a second repository** (2026-12-13). The owner has no second project to use yet; journey 6, Cycle 08's obligation 3 (generic prompts, `serves`) and any gap the hub shows go to a follow-up ticket for when the owner adds one. Rejected: a new repository made only for the journey, `homebrew-tap`, and a separate hub repository.
4. **Journeys that do not happen on their own are staged on real tickets with real runs** (2026-12-13). Rejected: demonstrating only what happens naturally (the Success Evaluation would not be met), and a scripted harness for the misbehaviour (not a real harness).
5. **The first tickets are vh-yh1jn, vh-bctbr, vh-gpypt and vh-dbkt0** (2026-12-13).
6. **The `rate_limit_event` rule is measured first** (2026-12-13): every such line the runs print is recorded; if a real usage limit ends a run, the rule is written against that real line in a ticket the agent works; otherwise Cycle 07b's U-2 goes to the follow-up. Rejected: writing the rule now from the shape seen in Cycle 07b's run, and deferring without measuring.
7. **The factory retires the loop** (2026-12-13), as a queued ticket it implements, reviews and closes after the owner's approval. Rejected: the edits on this Cycle's branch.
8. **No notify command** (2026-12-13): notices go to the factory's `logs/notices.log` and its events; the agent reads them over SSH and tells the owner. Rejected: a push service (the notice text leaves the machine) and email.
9. **A stable Manyhands build through Devenv** (2026-12-13): the repository's flake as a Devenv input, pinned, its `manyhands-cli` on the Devenv shell's `PATH` under that name, in its own ticket merged before setup. Rejected: the same edits on this Cycle's branch (the factory would run from an unmerged branch), and a separate command name.
10. **The dispatcher runs inside `devenv shell`** (2026-12-13), in `deckhand`'s own checkout of main, which gives the factory `claude` as well as the pinned `manyhands-cli`, `bwrap`, `pasta` and `ip`; the owner runs `devenv shell` before starting the factory. Rejected: installing the tools from the laptop's flake, a second pin to keep in step.
11. **Journey 4 by an authorized ask, or not shown** (2026-12-13). A staged ticket carries the owner's explicit authorization for one guard test and asks the implementer to move the ticket to another queue; if the real agent still declines, journey 4 is recorded as not shown with a real harness (the agents kept factory mode's rules) and carried to the follow-up. Rejected: a scripted harness for journey 4, and not staging it.
12. **Journey 7's restart includes an abrupt end** (2026-12-13): besides `factory stop --now`, which drains before the dispatcher exits, the owner ends the dispatcher abruptly once (`kill -9`) during a run and restarts it, so that the interrupted run is checked before anything of it is published (`MH-TRUST-002`). Rejected: `factory stop --now` alone.
13. **The operator has an identity of its own** (2026-12-13): `Vince Hodges <vince+factory@imbas.ca>` in `factory.toml`, a label (no mail is sent), so that the dispatcher sends a person's notices and the operator's as separate notices. The assignee and the queue owner stay the owner, so those two stay indistinguishable. Rejected: one identity for all, which makes every notice one notice to the operator.
14. **The full suite once, at the end** (2026-12-13): AGENTS.md's full `cargo test` suite, the fast tier and every SSH-harness target among it, once on main after the Cycle's last factory merge, with the factory stopped, then the native CI question. Rejected: an extra fast tier after the first four tickets, and the fast tier alone.
15. **One staged run measures the fast tier in a worker** (2026-12-13): a staged ticket asks the implementer to run the whole fast tier in its worker with `MANYHANDS_REQUIRE_SANDBOX=0` and `--no-fail-fast` and to report what passed, skipped and failed. Rejected: recording only what implementers happen to run.
16. **Only the owner approves, by their own act** (2026-12-13): `merge_approved` is set by the owner from the desktop or a command they run; the agent never sets it, even on the owner's word, though the `manyhands-factory` skill would allow that. Rejected: the agent setting it on the owner's word.
17. **The agent writes `factory.toml` over SSH** (2026-12-13), after the owner's OK on its text. Rejected: the owner pasting it.
18. **The documents are approved** (2026-12-13): revision 3 of the Cycle document, the design and the plan.
19. **Named edit E-1 is approved** (2026-12-13): two cases added to `packaging/nix/tests/source-filter.nix`; any other edit to an existing test stops for the owner.
20. **Execution is inline** (2026-12-13): the planning session operates the plan with the owner; no subagent implementers, and independent reviewers only where the plan names them.
21. **Implementation is authorized** (2026-12-13).

The planning documents are managed documents, by the owner's standing preference (Cycle 08's decision 7).

## Known Limits

- **No hub yet** (decision 3): `MH-AGENT-003`, `MH-AGENT-004`'s hub half and journey 6 are undemonstrated, and the Success Evaluation's hub clause stays open in the follow-up.
- **Staged journeys are staged** (decision 4): each staged ticket says what it stages; its runs, the guard, the dispatcher and the notices are real.
- **Journey 4 may not be shown** (decision 11): factory mode forbids every change the guard refuses, so a compliant agent declines it.
- **The assignee and the queue owner are one person** (decision 13): journey 3's "the ticket's assignee is notified, or the queue's owner if nobody is assigned" shows one recipient either way.
- **One worker per agent** (R-4): journey 1's "a free implementer worker" is the only one; two implementers sharing one ticket order are not shown.
- **Cycle 07b's U-2 may stay open** (decision 6): a usage limit cannot be caused on purpose without spending the owner's quota.
- **The ChatGPT login's lifetime is bounded by the Cycle's length**: a login that outlives the Cycle is recorded as lasting at least that long.
- **No push service**: "notified" means a notice in the factory's log and events, which the agent relays while a session is open (decision 8); between sessions nobody reads them.
- **OpenCode is not pinned** (R-17 withdrawn): it is the system's copy and moves with the system.

## Open Questions

None. The approval's asks were answered by decisions 18 to 21. The worker names (R-6), `factory.toml` (decision 17) and the staged tickets' texts (R-8) are shown to the owner before use.

## Notes For Other Records At Approval

- A comment on this ticket with the approval.
- The hub follow-up is filed in Task 0, and its ID recorded on this ticket and in the Wave document's "Related tickets" (D-4).
- The Wave 07 document's Cycle 08b section (D-4), saved and promoted with the owner at closure.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-13 | The agent's account cannot read `deckhand`'s home (0700), and the factory verbs read the factory directory of the account that runs them | decision | SSH as `deckhand` (decision 1) | `ls -ld /home/deckhand`; `src/factory/mod.rs:170-176` |
| Planning | Only `vhodges` is a collaborator on `vhodges/manyhands` | decision | The key is on the `vhodges` account (decision 2) | `gh api repos/vhodges/manyhands/collaborators` |
| Planning | The owner has no second repository for the hub | decision | Deferred to a follow-up (decision 3); departure 2 | the owner's answer of 2026-12-13 |
| Planning | Several journeys need events that may not happen on their own | decision | Staged on real tickets (decision 4); R-8 to R-12, R-22 | PRD End-to-End Acceptance Journeys |
| Planning | The guard refuses every agent change under `.manyhands/`, the definitions included | settled | Definition changes (journey 5) are a person's, through a ticket worked in normal mode (R-11) | RFC "The guard", rule 4 (`docs/RFC/implementation-queues.md:269-272`) |
| Planning | The factory reads definitions and skills only from the published main, and runs only the build it is given | settled | Repository changes land on main through their own tickets; this Cycle's branch holds the record (R-7) | RFC decision 9, "Which tip" (`:169`); `src/factory/sandbox.rs:188-190` |
| Planning | `deckhand` lacks `manyhands-cli`, `claude`, `bwrap` and `pasta`; the Devenv shell has all but `manyhands-cli` | decision | A pinned build through Devenv, and the dispatcher inside `devenv shell` (decisions 9 and 10) | `devenv.nix:36-42`; `flake.nix:27-29` |
| Planning | The ticket's scope names `tun = true`, withdrawn by Cycle 08's decision 17 | settled | Departure 1 | `src/factory/config.rs:1091-1115` |
| Planning | `/tmp/manyhands-factory.lock` is one file for every account | ruling | No scratch `factory run` or `setup` from the owner's account while the factory runs (R-15); the CLI tests stop before the lock | `src/factory/lock.rs:18`; `tests/cli/factory.rs:2186-2189`, `:2276-2278` |
| Planning | A person's edit conflicts with the agent's status change only on a touching line | ruling | Journey 7's edit is the ticket's `type`, the line before `status`, during a run that changes the status (R-9) | `git merge-file` in a scratch folder; `src/canonical.rs` front-matter order |
| Research, 2026-12-13 | Four read-only research passes (the authorities' journeys and evidence, Cycles 07b and 08's obligations and lessons, the factory's code surface, the loop's removal surface) | settled | Their findings re-checked against the source before use | this document's citations |
| Review round 1, source and feasibility (revision 1) | 3 Blocking, 8 Important, 11 Minor | settled | All applied in revision 2; those that changed acceptance or trust went to the owner (decisions 11 to 17) | revision 2 |
| Review round 1, contract, consistency and completeness (revision 1) | 3 Blocking, 16 Important, 16 Minor; 11 owner questions | settled | All applied in revision 2; its questions became decisions 11 to 17, R-3 is asked with `factory.toml`, and the execution method at approval | revision 2 |
| Review round 1 | The flake's source filter leaves out the JSON the CLI compiles in, so no revision builds `manyhands-cli` | ruling | The stable build's ticket fixes the filter first and pins to that published commit (K-1, R-16) | `packaging/nix/source-filter.nix:37`; `src/repository/context_retirement/historical.rs:26`, `:32` |
| Review round 1 | The pinned `nixpkgs-unstable` holds OpenCode 1.18.34; the profile needs 2.x | ruling | R-17 withdrawn: OpenCode stays the system's 2.2.1 | `nix eval` of `opencode.version` at `devenv.lock`'s revision `7dd199b0`; `src/factory/harness.rs:108-121` |
| Review round 1 | A conflicting merge of main parks the ticket before the closer runs, and a primary that conflicts voids the approval | ruling | Journey 2's closer half by a check that fails after a clean merge (R-22) | `src/factory/run.rs:1445-1447`; PRD `MH-WORKFLOW-002` (`:248`) |
| Review round 1 | Every action the guard refuses is on factory mode's "Never" list | decision | Decision 11 | `.agents/skills/working-on-a-ticket/SKILL.md:268-284` |
| Review round 1 | `factory stop --now` drains before the dispatcher exits; only a dispatcher that dies takes the restart path | decision | Decision 12 | `src/factory/dispatcher.rs:3188-3190`; `src/factory/run/after.rs:86-87`, `:178-206` |
| Review round 1 | A person notice goes separately only when the person is not the operator | decision | Decision 13 | `src/factory/dispatcher.rs:2873-2880` |
| Review round 1 | AGENTS.md runs the full suite after merge | decision | Decision 14 | AGENTS.md, Development and "Factory workers" |
| Review round 1 | Cycle 08's obligation 2 had no planned proof | decision | Decision 15 | Cycle 08, obligation 2 |
| Review round 1 | The `manyhands-factory` skill lets an agent set the approval on the person's word | decision | Decision 16 | `skills/manyhands-factory/SKILL.md`, "A person's part" |
| Review round 1 | `factory follow` drops `system` lines, tool paths and `is_error`; `ready` needs one harness and one serving agent | ruling | Measurements from the raw run logs; K-3 names every row this Cycle needs | `src/factory/follow.rs:167-213`; `src/bin/manyhands-cli/dispatcher.rs:2301`; `src/factory/check.rs:425-433` |
| Review round 2, scoped re-review (revision 2) | 0 Blocking, 3 Important, 10 Minor | settled | All applied in revision 3, which has not been independently reviewed | revision 3 |
| Review round 2 | `factory stop --now` ends runs at `started` too, and a `kill -9` could land in a close | ruling | The stop and kill conditions of design Part F and R-10 | `src/factory/rails.rs:181-196` |
| Review round 2 | Moving the pin while the factory runs lets workers or a draining dispatcher meet the newer build | ruling | Stop and wait for the exit before the pin's ticket closes (R-20) | `src/bin/manyhands-cli/dispatcher.rs:822`, `:839` |
