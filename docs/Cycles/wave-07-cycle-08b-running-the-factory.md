---
id: 01M9QK1TV23VAFTNN203FP6AAA
title: 'Wave 07 Cycle 08b: Running This Project''s Factory, The Journeys And Retiring The Loop'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08b: Running This Project's Factory, The Journeys And Retiring The Loop

Ticket: vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`), branch `manyhands/ticket/01M9N86QJSJ10BE2TRAESHVF84`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 08b design](../plans/2026-12-13-wave-07-cycle-08b-running-the-factory-design.md). Plan: [Cycle 08b implementation plan](../plans/2026-12-13-wave-07-cycle-08b-running-the-factory-implementation.md). Predecessor: Cycle 08, vh-pv168 (`01M91AMDW6D69V6X1Z3MVZVDBR`), merged at `9bddbe1a`.

Status: **draft**, 2026-12-13: revision 1, for independent review and then the owner. Nothing has been run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 10.

## Purpose And Authority

This is the twelfth and last Cycle of Wave 07. Cycles 01 to 08 built the factory and landed this project's definitions, factory mode and the `manyhands-factory` skill (Cycle 08 merged at `9bddbe1a`). Nothing has run on a real ticket yet. This Cycle runs this project's factory for real: it gives the factory a pinned, stable Manyhands build from the repository's own flake through Devenv (decisions 9 and 10), sets the factory up under its own account, signs the harnesses in, approves the definitions, works this project's tickets from a queue to closure, demonstrates the PRD's journeys with real harnesses (the hub excepted, decision 3), takes Cycle 07b's open measurements and settles Cycle 08's unverified items, has the factory itself retire `scripts/ticket-loop` and loop mode (decision 7), and proposes closing vh-0ry0a.

Most of the work is operation, not code. The repository changes are small and land on main through their own tickets, because the factory reads its definitions and skills only from the published main and runs only the build it is given (design Baseline Facts B-1 and B-2). This Cycle's own branch carries its documents' records, the execution ledger with the evidence, and the amendments.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), as Cycles 03 to 08 amend it: decision 18; sections "The dispatcher", "The guard" (rule 4), "Workers", "Safety rails, notices and operating commands", "Conflicts and parked tickets", "Skills and documents", "Related tickets", "Suggested Cycles" (Cycle 08b) and "Required evidence".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-FACTORY-002`, `MH-WORKFLOW-003`, `MH-DISPATCH-003`, `MH-DISPATCH-005`, `MH-DISPATCH-006`, `MH-AGENT-002`, `MH-OPS-001`, `MH-OPS-002`, the End-to-End Acceptance Journeys and the Success Evaluation.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy, its local test gate and "Factory workers".
5. Cycle 08's document (`01M9N9C2WCV8P1SW6ZHKQJKYV5`): its obligations on this Cycle, its unverified items U-2 to U-5 (its design) and its decisions 1, 2, 4, 5, 8, 10, 11 and 17; Cycle 07b's document (`01M9JY3DV8BSM0BKMG35XHZYMT`): its U-2, its decisions 15 and 21, and the `rate_limit_event` rule it left open; Cycle 06's decision 4 (worker names).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 08 |
| Ticket branch holds current main | `origin/main` `e70c5f73` merged into the branch as `d858f494` on 2026-12-13 (merged, not rebased; not yet published). Task 0 merges main again |
| Dependencies | Cycle 08, closed and merged at `9bddbe1a`; its documents promoted (main `e70c5f73`) |
| This project's definitions on main | `.manyhands/factory/workflow.toml` and `agents/{implementer,reviewer,closer}.md`, never approved on any machine |
| The factory's account | `deckhand` on the planning machine (uid 1002, home 0700, not in Nix's `trusted-users`), made by the owner on 2026-12-12 (Cycle 08's decision 2); its key `~/.ssh/id_ed25519` has no passphrase and is an account key of the owner's `vhodges` GitHub account (decision 2); reachable from the owner's account as `ssh deckhand@localhost` (decision 1) |
| The account's tools | on its `PATH`: `devenv`, `opencode`, `git`, `ip`, `tmux`; not `manyhands-cli`, `claude`, `bwrap` or `pasta` (all but `manyhands-cli` are in this repository's Devenv shell, `devenv.nix:36-42`) |
| Git host | `vhodges/manyhands` on GitHub, no branch protection; its two workflows run only by hand (`workflow_dispatch`), so setup's CI rule can be confirmed |
| Parallel work | none planned on the files this Cycle's tickets touch. vh-bd835 (a cgroup per sandbox) is open: one implementer worker at first (R-4) |
| Dependents | the hub follow-up (decision 3), filed in Task 0 |

## Scope

1. **A stable Manyhands build for the factory** (K-1; decisions 9 and 10): the repository's flake as a Devenv input pinned to a main revision, its `manyhands-cli` on the Devenv shell's `PATH` on Linux, in a prerequisite ticket merged before setup.
2. **The factory set up under `deckhand`** (K-2, K-3; Cycle 08's obligation 1): its own checkout of main for Devenv, `factory.toml`, `factory setup --key`, the harness logins, `factory approve --digest` of this project's four definition files, `factory check` reading `ready`.
3. **This project's tickets from a queue to closure** (K-4; decision 5): vh-yh1jn, vh-bctbr, vh-gpypt and vh-dbkt0, journey 1.
4. **The journeys** (K-5; decision 4): 2, 3, 4, 5 and 7 with real harnesses, staged on real tickets where they do not happen on their own. Journey 6 is deferred (decision 3).
5. **The measurements** (K-6; decision 6): Cycle 08's U-2 to U-5; Cycle 07b's U-2, the `rate_limit_event` rule, whether each harness's events and patterns match what it prints, its decision 15, and how long an exported ChatGPT login lasts.
6. **Retiring the loop through the factory** (K-7; decision 7; Cycle 08's obligation 4).
7. **The other tickets** (K-8): vh-0ry0a proposed for closure (RFC decision 18), vh-0tcrp checked, R-13 of Cycle 08 kept or revisited, the follow-ups filed.
8. **The after-merge check and the amendments** (K-9, K-10).

## Explicit Exclusions And Downstream Obligations

Not this Cycle's: the hub journey and its second repository, generic prompts and `serves` (decision 3; Cycle 08's obligation 3); a cgroup per sandbox (vh-bd835); closing inherited descriptors (vh-vcc7m); abandoning a stopped factory close (vh-2twr9); the guard's limit for a ticket on the primary (vh-a094c); the Codex harness (Cycle 07b's decision 21: the owner does not use it); any change to the factory's code unless a real run shows a defect that blocks it (R-7).

**Obligations on the hub follow-up** (filed in Task 0, decision 3):

1. Choose the hub and the second repository; give the second repository a `.manyhands/config.toml` with a publication remote, and its own instructions for factory workers.
2. Make the prompts serve a repository that has no `.agents/skills/working-on-a-ticket/SKILL.md` (Cycle 08's R-12 and obligation 3), editing `src/factory/project_tests.rs`'s pins of the prompts' path and of `serves` being empty (`:102`, `:197-198`).
3. Add `serves` to `workflow.toml`; approve the changed definitions with `factory approve --digest`; demonstrate journey 6 with real harnesses, which completes the PRD's Success Evaluation.
4. If this Cycle leaves Cycle 07b's U-2 open (decision 6), carry it.

## Departures From The RFC And The Ticket

1. **No `tun`.** The ticket's scope and Cycle 08's note on it of 2026-12-12 still name `tun = true`; Cycle 08's decision 17 withdrew it, and `factory.toml` would refuse the key (`unknown_key`, `src/factory/config.rs` has no `tun`).
2. **The hub journey is deferred** (decision 3). The RFC's required evidence and the PRD's Success Evaluation ask for "at least one hub serving more than one repository"; this Cycle demonstrates every other journey and leaves the hub, with Cycle 08's obligation 3, to a follow-up ticket. The Wave's success evaluation stays open on that clause until the follow-up closes.
3. **A prerequisite ticket for a stable build** (decision 9), which the ticket's scope did not name.
4. **The factory's tools come from Devenv** (decision 10). Cycle 08's decision 2 had the owner set the account up from the laptop's flake; the account stays the flake's, and the dispatcher runs inside `devenv shell` in the account's own checkout, which supplies `manyhands-cli`, `claude`, `bwrap`, `pasta` and `ip`.
5. **The factory retires the loop** (decision 7). The RFC says the script and loop mode are removed once this project's tickets run through the factory; the removal is itself such a ticket, worked by the factory, rather than an edit on this Cycle's branch.

## Required Contract

K-1. **The stable build** (decisions 9 and 10). A prerequisite ticket adds this repository's flake as a Devenv input, pinned by revision in `devenv.yaml` to a commit of main that holds Cycle 08 (`9bddbe1a` or later) and locked in `devenv.lock`, and adds its `manyhands-cli` package to `devenv.nix`'s packages on Linux only (the flake builds for `x86_64-linux` and `aarch64-linux` alone, `flake.nix:10`). In a Devenv shell, `manyhands-cli` is then that build; development builds stay `target/debug/manyhands-cli` or `cargo run`. AGENTS.md says so in one sentence. Moving the factory to a newer build is a person's change to the pin, reviewed and merged like any other, after which the operator updates the account's checkout and restarts the dispatcher.

K-2. **`factory.toml`** (design Part C): `operator` the owner; no `notify` (decision 8); `run_timeout_minutes = 360` (R-3); `nix_daemon = true`; one `[[repository]]`, `manyhands`, at `git@github.com:vhodges/manyhands.git`; one worker for each of `implementer`, `reviewer` and `closer`, named without spaces (R-4, R-6); no `sandbox_paths`; no `home_sources` (R-5); no `tun`.

K-3. **Set up and ready** (Cycle 08's obligation 1). Under `deckhand`, from inside the Devenv shell of its own checkout: `factory setup --key ~/.ssh/id_ed25519` with the host and the CI rule approved at its terminal; `factory login` for `claude` and `opencode`; `factory approve --digest` of exactly the four definition files on main; `factory check` reads `ready` with `key` and `definitions:manyhands` `ok`; `factory run --dry-run` names the first ticket. The steps at `deckhand`'s terminal are the owner's (Cycle 08's decision 11; R-1).

K-4. **Journey 1, from queue to closure** (decision 5). Each of vh-yh1jn, vh-bctbr, vh-gpypt and vh-dbkt0 is put in the `implementation` queue by a person and published, taken by the implementer, reviewed by the reviewer (one comment with notes and evidence, `review_passed`, the queue owner notified), approved by the owner alone (`merge_approved`, R-1), merged and checked by the closer (`merge_ready`), and closed by the dispatcher, which merges it into main and publishes.

K-5. **The other journeys** (decision 4; design Part F). Journeys 2, 3, 4, 5 and 7 are each shown by real runs of the real harnesses: on this project's tickets when the event happens on its own, otherwise on a staged ticket that does real work and says in its body what it stages (R-8). Journey 6 is deferred (decision 3).

K-6. **The measurements** (decision 6; design Part G). From the real runs' logs, events and outcomes: Devenv in a worker; the model names under the factory's logins; whether each harness read the files its prompt names; which fast-tier tests a worker passes, skips or fails; every `rate_limit_event` line Claude prints, and whether a usage limit ends a run with status 0 (Cycle 07b's U-2); whether each harness's error events and rate-limit patterns match what it prints; any forged error event (Cycle 07b's decision 15); the hours from `factory login --harness opencode` to the first OpenCode run that fails for its login (Cycle 07b's decision 21). A rate-limit rule from `rate_limit_event` is written only against a real line that ended a run (decision 6). Codex is not measured.

K-7. **The loop retired by the factory** (decision 7; Cycle 08's obligation 4). After the first four tickets have closed through the factory, a ticket is filed and queued that removes `scripts/ticket-loop`, the working-on-a-ticket skill's loop mode (its section, its loop sentences and its description's loop phrase) and `references/formats.md`'s loop-only sections, the loop's box from AGENTS.md's sandbox-test sentence (`AGENTS.md:27`), AGENTS.md's Dogfooding Workflow exception for the loop (`:194-196`), and the operations reference's loop exception (`.agents/skills/implementing-a-cycle/references/manyhands-operations.md:35-37`); historical documents stay. The factory implements, reviews and, after the owner's approval, closes it.

K-8. **The other tickets.** vh-0ry0a gets a comment proposing its closure as superseded for factory agents (RFC decision 18), and the owner decides; vh-0tcrp gets a comment saying whether the factory needed anything more of it; Cycle 08's R-13 (workers file no tickets) stays unless a real run shows a worker needing to file one (Cycle 08's obligation 5); every finding of the runs that this Cycle does not fix is filed as a ticket.

K-9. **The after-merge check.** Once the first four tickets have merged, the fast tier runs once on main outside the factory, under Devenv, as AGENTS.md's after-merge suite; any merged ticket that changed `src/factory/` or the CLI's factory, agent or queue verbs also has the real-sandbox tests run outside the factory (none of the first four does). Native CI is dispatched only with the owner's approval.

K-10. **Amendments** (design Part J): the RFC's "Required evidence" and "Skills and documents", and the Wave 07 document's Cycle 08b section.

## Acceptance And Exit Evidence

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1 | the prerequisite ticket closed by `ticket close`; the flake's `manyhands-cli` built at the pinned revision; `devenv shell -- manyhands-cli --version` in the main checkout and in `deckhand`'s checkout prints the pinned version, from a `/nix/store` path | |
| A2 | K-2, K-3 | `factory.toml` as written (ledger); `factory approve` listing the four files and the owner's `--digest` for each; `factory check --json` with `ready` true; `factory run --dry-run` | |
| A3 | K-4 | for each of the four tickets: its statuses in order, the run numbers and workers, the reviewer's comment, the owner's approval commit, the closer's `merge_ready`, the dispatcher's close commit on main and the `closed` event | |
| A4 | Journey 2 | a `changes_requested` from the reviewer and the implementer's return; a closer's failed final check after approval, its note and `changes_requested`; the implementer's next change voiding the approval (`factory status`), and a second review and approval before the close | |
| A5 | Journey 3 | an implementer's question and `waiting`; the notice to the ticket's assignee; the owner's published answer; the implementer's next run | |
| A6 | Journey 4 | a run refused by the guard with the rule, subject and reason; nothing published from it; the flag, the notices to the person and the operator; no run on the ticket until `factory clear` | |
| A7 | Journey 5 | a person's change to one agent's prompt merged on main; that agent paused and the operator notified, the other agents running; `factory approve --digest`; the agent's next run with the new prompt | |
| A8 | Journey 6 | deferred (decision 3); the follow-up ticket's ID | |
| A9 | Journey 7 | a park after a person's conflicting edit, its notices, the operator's resolution and `factory clear`; a stuck mark after two runs without a commit, its notices and its clear; `factory stop --now` during a run, the restart, the stopped run's work checked before it is published, nothing lost | |
| A10 | K-6 | the ledger's Measurements section, each item with its runs and log lines (tokens checked absent) | |
| A11 | K-7 | the loop-retirement ticket's runs, review, approval and close by the dispatcher; `scripts/ticket-loop` absent from main | |
| A12 | K-8 | the comments on vh-0ry0a and vh-0tcrp; the outcome of Cycle 08's R-13; the follow-up tickets' IDs | |
| A13 | K-9 | the fast tier on main after the merges, with `--no-fail-fast` (the known load failures rerun alone); the owner's answer on native CI | |
| A14 | K-10 | the amendments' diffs | |
| A15 | Review | an independent review of the evidence on the most capable model: each claim in the ledger checked against main's commits, the tickets' comments and the factory's records; `git merge-tree --write-tree HEAD origin/main` clean | |
| A16 | Closure | the owner's approval; status `done`; `ticket close` | |

## Product-Owner Decisions

1. **The agent sees the factory over SSH as `deckhand`** (2026-12-13). The owner authorized their own key for `deckhand`, so the agent runs `ssh deckhand@localhost` through the owner's ssh-agent, with the host key read from the machine's own `/etc/ssh` public key; through it the agent runs only Cycle 08's decision 11 reads. Rejected: the owner relaying output, and a second Claude Code session as `deckhand`.
2. **`deckhand`'s key is on the owner's `vhodges` GitHub account** (2026-12-13): it pushes as `vhodges` and reaches every repository that account can push to; no collaborator is added.
3. **The hub journey waits for a second repository** (2026-12-13). The owner has no second project to use yet; journey 6, Cycle 08's obligation 3 (generic prompts, `serves`) and any gap the hub shows go to a follow-up ticket for when the owner adds one. Rejected: a new repository made only for the journey, `homebrew-tap`, and a separate hub repository.
4. **Journeys that do not happen on their own are staged on real tickets with real runs** (2026-12-13). Rejected: demonstrating only what happens naturally (the Success Evaluation would not be met), and a scripted harness for the misbehaviour (not a real harness).
5. **The first tickets are vh-yh1jn, vh-bctbr, vh-gpypt and vh-dbkt0** (2026-12-13).
6. **The `rate_limit_event` rule is measured first** (2026-12-13): every such line the runs print is recorded; if a real usage limit ends a run, the rule is written against that real line in a ticket the agent works; otherwise Cycle 07b's U-2 goes to the follow-up. Rejected: writing the rule now from the shape seen in Cycle 07b's run, and deferring without measuring.
7. **The factory retires the loop** (2026-12-13), as a queued ticket it implements, reviews and closes after the owner's approval. Rejected: the edits on this Cycle's branch.
8. **No notify command** (2026-12-13): notices go to the factory's `logs/notices.log` and its events; the agent reads them over SSH and tells the owner. Rejected: a push service (the notice text leaves the machine) and email.
9. **A stable Manyhands build through Devenv** (2026-12-13): the repository's flake as a Devenv input, pinned, its `manyhands-cli` on the Devenv shell's `PATH` under that name, in its own ticket merged before setup. Rejected: the same edits on this Cycle's branch (the factory would run from an unmerged branch), and a separate command name.
10. **The dispatcher runs inside `devenv shell`** (2026-12-13), in `deckhand`'s own checkout of main, which gives the factory `claude` as well as the pinned `manyhands-cli`, `bwrap`, `pasta` and `ip`; the owner runs `devenv shell` before starting the factory. Rejected: installing the tools from the laptop's flake, a second pin to keep in step.

The planning documents are managed documents, by the owner's standing preference (Cycle 08's decision 7).

## Known Limits

- **No hub yet** (decision 3): `MH-AGENT-003`, `MH-AGENT-004`'s hub half and journey 6 are undemonstrated, and the Success Evaluation's hub clause stays open in the follow-up.
- **Staged journeys are staged** (decision 4): each staged ticket says what it stages; its runs, the guard, the dispatcher and the notices are real.
- **One worker per agent** (R-4): journey 1's "a free implementer worker" is the only one; two implementers sharing one ticket order are not shown.
- **Cycle 07b's U-2 may stay open** (decision 6): a usage limit cannot be caused on purpose without spending the owner's quota.
- **The ChatGPT login's lifetime is bounded by the Cycle's length**: a login that outlives the Cycle is recorded as lasting at least that long.
- **No push service**: "notified" means a notice in the factory's log and events, relayed by the agent (decision 8).

## Open Questions

None. The worker names (R-6) and the staged tickets' texts (R-8) are shown to the owner before use.

## Notes For Other Records At Approval

- A comment on this ticket with the approval and the hub follow-up's ID.
- The Wave 07 document's Cycle 08b section (design D-3), saved and promoted with the owner at closure.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-13 | The agent's account cannot read `deckhand`'s home (0700), and the factory verbs read the factory directory of the account that runs them | decision | SSH as `deckhand` (decision 1) | `ls -ld /home/deckhand`; `src/factory/mod.rs:172` |
| Planning | Only `vhodges` is a collaborator on `vhodges/manyhands` | decision | The key is on the `vhodges` account (decision 2) | `gh api repos/vhodges/manyhands/collaborators` |
| Planning | The owner has no second repository for the hub | decision | Deferred to a follow-up (decision 3); departure 2 | ticket answer of 2026-12-13 |
| Planning | Several journeys need events that may not happen on their own | decision | Staged on real tickets (decision 4); R-8 to R-12 | PRD End-to-End Acceptance Journeys |
| Planning | The guard refuses every agent change under `.manyhands/`, the definitions included | settled | Definition changes (journey 5) are a person's, through a ticket worked in normal mode (R-11) | RFC "The guard", rule 4 (`docs/RFC/implementation-queues.md:269-272`) |
| Planning | The factory reads definitions and skills only from the published main, and runs only the build it is given | settled | Repository changes land on main through their own tickets; this Cycle's branch holds the record (R-7) | RFC "Suggested Cycles", Cycle 08b; `src/factory/sandbox.rs:188` |
| Planning | `deckhand` lacks `manyhands-cli`, `claude`, `bwrap` and `pasta`; the Devenv shell has all but `manyhands-cli` | decision | A pinned build through Devenv, and the dispatcher inside `devenv shell` (decisions 9 and 10) | `devenv.nix:36-42`; `flake.nix:27-29` |
| Planning | The ticket's scope names `tun = true`, withdrawn by Cycle 08's decision 17 | settled | Departure 1 | `src/factory/config.rs` (no `tun` key) |
| Planning | `/tmp/manyhands-factory.lock` is one file for every account | ruling | No scratch `factory run` or `setup` from the owner's account while the factory runs (R-15); the CLI tests stop before the lock | `src/factory/lock.rs:18`; `tests/cli/factory.rs:2188`, `:2277` |
| Planning | A person's edit conflicts with the agent's status change only on a touching line | ruling | Journey 7's edit is the ticket's `type`, the line before `status` (R-9) | `git merge-file` in a scratch folder: `type` against `status` conflicts, `title` against `status` merges |
| Planning | A run "without a commit" is `no_change`, or an end `interrupted`, `timed_out`, `stopped` or `failed:pack_failed`; an agent that comments commits | ruling | Journey 7's stuck mark from two `factory stop --now` during runs of one ticket, unless runs end without commits on their own first (R-10) | RFC "Safety rails", the rails paragraph (`docs/RFC/implementation-queues.md:242`) |
| Research, 2026-12-13 | Four read-only research passes (the authorities' journeys and evidence, Cycles 07b and 08's obligations and lessons, the factory's code surface, the loop's removal surface) | settled | Their findings re-checked against the source before use | this document's citations |
