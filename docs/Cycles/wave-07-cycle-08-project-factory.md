---
id: 01M9N9C2WCV8P1SW6ZHKQJKYV5
title: 'Wave 07 Cycle 08: This Project''s Factory: Definitions, Skills And Checks'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08: This Project's Factory: Definitions, Skills And Checks

Ticket: vh-pv168 (`01M91AMDW6D69V6X1Z3MVZVDBR`), branch `manyhands/ticket/01M91AMDW6D69V6X1Z3MVZVDBR`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 08 design](../plans/2026-12-12-wave-07-cycle-08-project-factory-design.md). Plan: [Cycle 08 implementation plan](../plans/2026-12-12-wave-07-cycle-08-project-factory-implementation.md). Follow-on: Cycle 08b, vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`).

Status: **draft**, revision 1, 2026-12-12. Not approved. Nothing has been built or run for this Cycle.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 7.

## Purpose And Authority

This is the eleventh Cycle of Wave 07. Cycles 01 to 07b built the factory: ticket fields, definitions and their approval, the guard and the approval check, the dispatcher, the sandbox, the harnesses and their logins (07b merged at `7528507c`). Nothing in this repository uses it yet. This Cycle lands what this project's own factory needs before it can run a ticket: `factory check`'s definition and key checks, which Cycle 07b left to it; an opt-in `/dev/net/tun` in the harness's sandbox, so that this project's own sandbox tests run in a worker; this project's definitions; a factory mode in the working-on-a-ticket skill; the `manyhands-factory` skill; and AGENTS.md's rules for factory workers. Cycle 08b (vh-w8n63) then sets up the factory on the owner's machine, works this project's tickets through it, demonstrates the PRD's journeys and retires `scripts/ticket-loop` (decision 1).

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 07b amend it: decisions 9, 16, 17 and 18; sections "Definitions", "The factory directory", "Workers" (the sandbox, and Cycle 07's and 07b's amendments), "Safety rails, notices and operating commands" (`factory check`, and Cycle 07's and 07b's amendments), "Skills and documents", "Related tickets", "Suggested Cycles" and "Required evidence".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-FACTORY-001` (this project's workflow as configuration, offered as an example to copy), `MH-FACTORY-002`, `MH-WORKFLOW-001`, `MH-WORKFLOW-003`, `MH-AGENT-001`, `MH-AGENT-002` and `MH-OPS-003` (the self-check).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and their obligations on it: Cycle 07b (document `01M9JY3DV8BSM0BKMG35XHZYMT`: its obligations on Cycle 08 and its decision 6; its comment on this ticket of 2026-12-11); Cycle 07 (document `01M9EHCY4KG9R1P69EP608BCEQ`: its scope line for Cycle 08, "with `nix_daemon = true` if its workers use Devenv", and its decisions 10 and 23); Cycle 06 (its decisions 4 and 5, noted on this ticket on 2026-12-08); Cycle 04 (its exclusion of this project's definitions and the `manyhands-factory` skill).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-4).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 07b |
| Ticket branch holds current main | `origin/main` `2ea99834` merged into the branch as `020e4c53` on 2026-12-12 (merged, not rebased; published). Task 0 merges main again |
| Dependencies | Cycles 02, 06, 06b, 06c, 07 and 07b, closed and merged (07b at `7528507c`). vh-pv168 is ready |
| Shared files | Cycle 07's and 07b's `src/factory/{config,sandbox,stage,host,check,login}.rs` and their tests; the CLI's `dispatcher.rs` and its tests; `src/repository/keys/` and `src/repository/transport/agent.rs`; the `factory_check` schema and golden; `docs/RFC/cli-contract.md`; the skills in `skills/` and `.agents/skills/`, and `tests/cli/skills.rs` |
| Parallel work | none planned on these files. vh-vcc7m (descriptors before `prepare` and `pack`), vh-bd835 (a cgroup per sandbox), vh-2twr9 (a factory close that cannot be abandoned) and vh-a094c (the guard and a ticket on the primary) are open and unscheduled; none is needed here, and vh-a094c does not touch tickets made with `ticket create` |
| Dependents | Cycle 08b (vh-w8n63) |
| Deployments | none: no factory directory on any machine, and no `.manyhands/factory/` in this repository |
| Tools on the planning machine | bubblewrap 0.12.0 on `PATH`, pasta and `ip` through Devenv, `/dev/net/tun` present; Claude Code 2.1.291, Codex 0.154.0 and OpenCode on `PATH`; the planning account is a trusted Nix user (`trusted-users = root vhodges`), so `nix_daemon = true` would refuse here |

## Scope

1. **`tun`** (K-1, K-2; decision 3): a `factory.toml` setting that gives the harness's sandbox `/dev/net/tun`, and `factory check`'s `tun` probe.
2. **`factory check`'s key and definition checks** (K-3 to K-6; decision 6, Cycle 07b's decision 6).
3. **This project's definitions** (K-7; decisions 4 and 5): `.manyhands/factory/workflow.toml` and the implementer, reviewer and closer agents.
4. **Factory mode** in the working-on-a-ticket skill (K-8).
5. **The `manyhands-factory` skill** (K-9).
6. **AGENTS.md's rules for factory workers** (K-10; decisions 2 and 5).
7. **The document amendments** (K-11; design D-1 to D-6).

## Explicit Exclusions And Downstream Obligations

Not this Cycle's (decision 1): the factory's account, its `factory.toml`, `factory setup`, the factory's key and its access to the Git host, `factory login`, `factory approve` of these definitions, any real run, the PRD's journeys, the hub and its second repository, Cycle 07b's measurements (its U-2, the `rate_limit_event` rule, each harness's events and patterns, the lifetime of an exported ChatGPT login, Codex's first sign-in), retiring `scripts/ticket-loop` and loop mode, vh-0ry0a and vh-0tcrp. Also not this Cycle's: a cgroup per sandbox (vh-bd835), closing inherited descriptors (vh-vcc7m), abandoning a stopped factory close (vh-2twr9) and the guard's limit for a ticket on the primary (vh-a094c).

**Obligations on Cycle 08b** (vh-w8n63):

1. Set up this project's factory on the owner's machine under the account of decision 2, with `nix_daemon = true`, `tun = true`, the worker roster of Cycle 06's decision 4 and the `home_sources` of Cycle 07b's obligation 2, and approve this Cycle's definitions there with `factory approve --digest` (they land by this Cycle's close, not by a definition write: departure 2).
2. Its first real runs settle this Cycle's U-2 and U-4 (Devenv in a worker; the harnesses reading the skill), and Cycle 07b's measurements.
3. Add `serves` to `workflow.toml` if this repository is the hub (no command writes `serves`: departure 2), and record the second repository's own instructions.
4. Remove loop mode, `scripts/ticket-loop`, AGENTS.md's sentences about the loop (the `/dev/net/tun` sentence and the Dogfooding Workflow's exception) and the operations reference's loop exception, once this project's tickets have run through the factory.
5. Revisit R-13 (factory mode files no tickets) once a real run shows a worker's `ticket create` passing the guard.

## Departures From The RFC And The Ticket

1. **The Cycle is split** (decision 1). The RFC's suggested Cycle 8 and the ticket's scope included the first real tickets, the journeys, the hub and retiring the script; they are Cycle 08b's, and so is the RFC's required evidence. The dispatcher runs only the definitions on the published primary, and a worker follows the skills on the ticket branch it is given, which is cut from the primary: both must be on main before any real run, and this Cycle's branch reaches main only when it closes.
2. **The definitions land as files with this Cycle's close**, not through `agent add` and `queue add`. `queue add` refuses when `workflow.toml` is absent (`path_not_found`, `src/factory/write.rs:403-410`), and no command writes `statuses`, `approval`, `reserved_fields`, `actions` or `serves`. So they are not approved by a write: Cycle 08b approves them with `factory approve --digest` on the owner's machine, which `MH-AGENT-002` allows.
3. **The harness's sandbox may get a device** (decision 3). The RFC's sandbox mounts the system read-only and gives a private `/dev`; with `tun = true` the harness's sandbox, and only it, also gets the host's `/dev/net/tun`. Ruling 10-3 of Cycle 07 gave the loop's box the same device.
4. **`factory check` reads the factory's own data after setup** (decision 6). The RFC's amendments say it needs no `factory setup` and creates nothing under the factory directory. Before setup that still holds. Once `<factory>/data/manyhands.sqlite3` and `<factory>/store.sqlite3` exist, it opens them as `factory status` does, which can migrate a registry an older build wrote (K-5).
5. **Factory mode is added beside loop mode.** The RFC says loop mode is replaced; it also says the script and loop mode are removed once this project's tickets run through the factory. Both go in Cycle 08b; until then the skill has three modes.

## Required Contract

K-1. **The `tun` setting.** `factory.toml` takes `tun`, a boolean, false when absent; another type is `wrong_type`. The template names it, commented out, with its cost (decision 3). With `tun = true`, every harness sandbox (a run's harness stage and the scratch harness sandbox of `factory check` and of `factory run`'s start check) binds the host's `/dev/net/tun` at the same path, after its private `/dev` and only if the host has it (`--dev-bind-try`). No other shape (`prepare`, `pack`, `login`) gets it, whatever the setting. With `tun` false or absent, every sandbox is as Cycle 07b left it.

K-2. **The `tun` probe.** `factory check` gains a twelfth probe, `tun`, after `nix_store`, run in the scratch harness sandbox like the other probes, and part of `factory run`'s start check as they are:

| Setting | Inside the scratch harness sandbox | State and reason |
| --- | --- | --- |
| `tun = true` | `/dev/net/tun` opens for reading and writing | `ok`: the tun device is there exactly when the settings say |
| `tun = true` | it does not open (absent on the host, or refused) | `failed`: the tun device cannot be opened |
| `tun` false | `/dev/net/tun` is absent | `ok` |
| `tun` false | `/dev/net/tun` is there | `failed`: the tun device is there |

So `factory run` refuses to start with `tun = true` on a machine where the device cannot be opened, as it refuses for any failed probe.

K-3. **The key check.** After the harness and login checks, `factory check` adds one check, `key`, of the factory's own data directory (`<factory>/data`), from local state only, without a prompt and without the network:

| Finding | State | Reason |
| --- | --- | --- |
| the factory is not set up (K-5) | `skipped` | the factory is not set up: run factory setup |
| no key is selected | `missing` | no key is selected: run factory setup --key |
| the selected key's file is missing or cannot be read | `failed` | the selected key cannot be read |
| the key may have a passphrase and ssh-agent does not hold it | `failed` | the key has a passphrase and ssh-agent does not hold it, so factory run would ask for it at a terminal |
| a repository of `factory.toml` that is registered has a publication host with no pin, or a pin that needs approving again | `failed` | the host of <repository> is not approved: run factory setup (or: has changed its key) |
| otherwise | `ok` | the key can be used without a prompt and every repository's host is approved |

"May have a passphrase" is the transport's own judgement (`source_may_need_passphrase`); "ssh-agent holds it" asks the agent of the shell that runs the check, as `factory run` started from that shell would. The first finding in the table's order wins; a `failed` reason names a repository by its `factory.toml` name, never a path.

K-4. **The definitions checks.** After `key`, one check per `[[repository]]` of `factory.toml`, in its order, named `definitions:<name>`, read as `factory status` reads them (the survey at the published primary last fetched, with the runnable harnesses), without the machine's lock and without the network:

| Finding | State | Reason |
| --- | --- | --- |
| the factory is not set up (K-5) | `skipped` | the factory is not set up: run factory setup |
| the factory's records cannot be read | `failed` | the factory's records could not be read |
| the repository is skipped because its clone is missing | `missing` | its clone is missing: run factory setup |
| it is skipped for any other reason (not registered, clone changed, CI rule not confirmed, not set up, pull-request mode, recovery required) | `failed` | the reason in plain words |
| at least one agent of `factory.toml` serves it | `ok` | served by <agents>; and, when there are any, the agents paused for it with their reasons, and the agents `factory.toml` names that its definitions do not define |
| no agent serves it | `failed` | each agent paused for it with its reason (a definition waiting for approval, an invalid or hidden definition, a workflow problem, a harness this machine cannot run, a conflict), or that no agent of `factory.toml` is defined for it |

K-5. **Before and after setup.** The factory is set up when `<factory>/data/manyhands.sqlite3` and `<factory>/store.sqlite3` are both files. Before that, `key` and every `definitions:<name>` are `skipped` and `factory check` still creates nothing under the factory directory. After it, the check opens the factory's data directory and store as `factory status` does; it takes no lock, fetches nothing and writes no record of its own.

K-6. **`ready`.** `ready` is true when every sandbox check is `ok`, at least one harness has every one of its own checks `ok` (Cycle 07b), and, once the factory is set up, `key` is `ok` and at least one `definitions:<name>` is `ok`. `factory run`'s start check is unchanged except that it now includes the `tun` probe (K-2): the key and definition checks never stop it.

K-7. **This project's definitions.** `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/{implementer,reviewer,closer}.md` (design Part F), forming one valid set:

| | Workflow |
| --- | --- |
| Statuses | `open`, `implementing`, `waiting`, `review_ready`, `changes_requested`, `review_passed`, `merge_approved`, `merge_ready` |
| Approval | `merge_approved` |
| Reserved | `priority` (with `queue`, `assignee` and the worker record, always) |
| Queue | `implementation`, owned by the owner |
| Actions | `waiting` and `review_passed` notify; `merge_ready` closes |
| `serves` | none (Cycle 08b's) |

| Agent | Harness, model | May set | Takes, from the `implementation` queue |
| --- | --- | --- | --- |
| `implementer` | `claude`, `sonnet` | `implementing`, `waiting`, `review_ready` | `open`, `implementing` and `changes_requested`; `waiting` once a person has commented since it last did |
| `reviewer` | `opencode`, `openai/gpt-6.2-sol` | `review_passed`, `changes_requested` | `review_ready` |
| `closer` | `claude`, `sonnet` | `merge_ready`, `changes_requested` | `merge_approved` |

Each prompt names the role, the ticket, the worktree, AGENTS.md and the skill file by its path, and the signature line (K-8).

K-8. **Factory mode.** The working-on-a-ticket skill gains a section "Factory mode", for a worker whose prompt says so, beside its normal mode and loop mode. It states every rule of design Part G, each true of the guard and the worker's sandbox: where the worker is and which `--repo` it passes; that it writes tickets and comments only through the CLI and its work only by commits on the ticket branch; what it must never do (push, fetch, call `gh`, publish, close, make another branch, commit to the primary, rewrite a commit, touch another item, `.manyhands/` beyond its ticket's save and its own comments, the reserved fields, Git's own files); to set only its role's statuses; to commit before it stops; that its result is the ticket's status and one comment; the signature line; the checks of its role (decision 5); and the three roles' steps.

K-9. **The `manyhands-factory` skill.** A twelfth user-facing skill, in `skills/` and `.agents/skills/` with the same text, linked from the overview's "Which skill next" table and the README: the factory's definitions (files, keys, conditions, placeholders) and how to read, write and approve them; this project's workflow as an example to copy (`MH-FACTORY-001`); the local settings; the operating commands and who runs each (design R-16); how a person approves (a status change published from their own clone); the rule never to run Git, or anything, in a worker's folder or the factory's clones; never to register the factory's clones in one's own data directory; and the codes. Every command in it is catalogued and every JSON example matches its input schema (`tests/cli/skills.rs`).

K-10. **AGENTS.md for factory workers.** A section that says what changes in a worker (decisions 2 and 5): follow the skill's factory mode; the Dogfooding Workflow and "Working on a ticket" do not apply; Cargo still runs through Devenv, which the factory's Nix daemon and `tun` make possible; the checks each role runs; no native CI and no push. The sandbox-test sentence names factory workers beside the loop's box.

K-11. **Amendments** (design D-1 to D-6): the RFC's sandbox, factory-directory and `factory check` text; the CLI contract's `factory check` row; the RFC's "Skills and documents"; the Wave document's Cycle 08 and 08b sections.

## Acceptance And Exit Evidence

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1 | `factory::config_tests::the_settings_parse` and the `wrong_type` table (E-1); `factory::sandbox_tests::the_arguments` rows with `tun` on for each shape (E-2) | planned |
| A2 | K-1's purpose (U-1) | `factory::host_tests::a_nested_sandbox_needs_tun` (real, test first, design checkpoint): a scripted harness starts pasta inside a harness sandbox, refused without `tun` and started with it | planned |
| A3 | K-2 | `factory::check_tests::the_tun_probe` (real) and the pinned probe lists (E-3, E-4); `factory run`'s start check refusing on a failed `tun` (the binary's `dispatcher_tests`) | planned |
| A4 | K-3 | `repository::keys::registry::tests::the_selected_key_readiness` (with `FakeAgent`); `repository::read::credentials::tests::the_publication_authorities`; `factory::check_tests::the_setup_checks` (unit table) | planned |
| A5 | K-4, K-6 | `factory::check_tests::the_setup_checks` (unit table: each finding, each skip, each pause, `ready`); the binary's `check_reports_the_setup_checks_once_set_up` | planned |
| A6 | K-5 | `tests/cli/factory.rs::factory_check_without_the_tools` and its golden (E-8); the binary's `check_answers_before_it_runs_and_reports_what_the_checks_found` (E-5): nothing created | planned |
| A7 | K-7 | `factory::project_tests::this_projects_definitions` reads the committed files as one valid set and checks K-7's tables, the queues the agents take from, and that the skill has the section the prompts name | planned |
| A8 | K-8, K-10 | the final review reads the skill's factory mode and AGENTS.md against design Part G, the guard (`src/factory/guard.rs`) and the sandbox | planned |
| A9 | K-9 | `tests/cli/skills.rs` (every test, by name; E-9) | planned |
| A10 | K-11 | the amendments' diffs, each count and name grepped from the source | planned |
| A11 | AGENTS.md's gates | the static gates; the fast tier under Devenv; every SSH-harness target (the change reaches `src/repository/keys/` and `src/repository/transport/`); `git merge-tree --write-tree HEAD origin/main` clean | planned |
| A12 | Review | the final whole-branch review on the most capable model, with a security lens on K-1, K-2 and K-3; one fix wave; its scoped re-review | planned |
| A13 | Closure | the owner's approval; status `done`; `ticket close` | planned |

## Product-Owner Decisions

1. **Split the Cycle** (2026-12-12). This Cycle builds and lands `factory check`'s definition and key checks, the `tun` setting, this project's definitions, factory mode, the `manyhands-factory` skill and AGENTS.md's worker rules, and closes normally. Cycle 08b (vh-w8n63, filed the same day, depending on this Cycle) writes the factory's local settings, sets it up, signs the harnesses in, approves the definitions, works this project's tickets through it, demonstrates the PRD's journeys and the hub, takes Cycle 07b's measurements, retires the loop and proposes closing vh-0ry0a. Rejected: one Cycle whose prompts carry factory mode's rules until the skill lands (the journeys would not exercise the skill), and a child ticket (the same work outside the Wave's Cycle list).
2. **The factory runs as its own unprivileged account** (2026-12-12). On the owner's machine, under an account that the Nix daemon does not trust, which the owner sets up from the NixOS flake on their laptop; its `factory.toml` says `nix_daemon = true`, and its workers run Cargo through Devenv as AGENTS.md says. Rejected: removing the owner's account from `trusted-users`, and workers that source an exported Devenv environment without the daemon. The account and its settings are Cycle 08b's.
3. **`/dev/net/tun` by an opt-in setting, `tun = true`** (2026-12-12). A boolean in `factory.toml`, off by default, binding the device into the harness's sandbox only, with a `factory check` probe and a security-focused review. Accepted cost, as Cycle 07's ruling 10-3: an agent can make tun devices in network namespaces it owns, and attach to a persistent tun or tap device that the factory's account owns (none, with a dedicated account). Rejected: a `devices` list (any device), and workers that skip the sandbox tests.
4. **The agents' harnesses and models** (2026-12-12). Implementer: Claude Code, Sonnet. Reviewer: OpenCode with the owner's ChatGPT login, SOL 6.2 (`openai/gpt-6.2-sol` in OpenCode's list on the planning machine). Closer: Claude Code, Haiku or Sonnet (Sonnet here: R-10). OpenCode implementers on DeepSeek Flash 4.1 may be added soon, so the implementer's instructions are the role's, not one agent's (R-19).
5. **Each role's checks, narrowed as AGENTS.md allows** (2026-12-12). The implementer, at `review_ready`: the static gates across the whole tree, the tests relevant to its change (AGENTS.md's narrowed fast tier for a ticket worked with the working-on-a-ticket skill) and the SSH targets AGENTS.md's table selects by path. The reviewer: reads the diff and the implementer's evidence, and reruns by exact name only what it doubts. The closer: the static gates and `git merge-tree`, and the relevant tests again only if the primary brought code since the review. The full suite and native CI run after merge.
6. **`factory check`'s new checks are local and count in `ready`** (2026-12-12): K-3 to K-6. Rejected: rows that leave `ready` as it was, and a host probe over the network.
7. **The planning documents are managed documents** (the owner's standing preference of 2026-11-25, first applied to Wave 06 Cycle 02): the Cycle document, design and plan are Manyhands documents with their own branches, saved and published with `document save` and `item sync` so that the owner reviews them in the desktop, and promoted with the owner after approval. The execution ledger stays on the ticket branch.

## Known Limits

- **The key check sees the checking shell's ssh-agent.** A dispatcher started from another shell may have another agent, or none.
- **The key check cannot tell a key the host refuses, or a host whose key changed since its pin**: both need the network (decision 6).
- **After setup, `factory check` opens the factory's registry as `factory status` does**, which can migrate one an older build wrote (departure 4).
- **`tun`'s cost** (decision 3): a worker can make tun devices in namespaces it owns and attach to a persistent tun or tap device of the factory's account.
- **Factory mode files no tickets** (R-13): a worker names follow-up work in its comment, and a person files it.
- **No real run in this Cycle.** Devenv in a worker (U-2), the harnesses reading the skill (U-4) and Cycle 07b's open measurements are Cycle 08b's.
- **Loop mode stays until Cycle 08b** (departure 5).

## Open Questions

None beyond the asks of the approval message.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-12 | The dispatcher runs only the definitions on the published primary, and a worker follows the skills of the ticket branch it is given, cut from the primary; this Cycle's branch lands only at its close | decision | Split (decision 1); departure 1 | RFC decision 9 and "Which tip"; `src/factory/run.rs:1487-1492` |
| Planning | The planning account is a trusted Nix user, so `nix_daemon = true` refuses (Cycle 07's decision 10), and a worker without the daemon cannot run Devenv | decision | A dedicated account (decision 2) | `/etc/nix/nix.conf`; `src/factory/check.rs:827-845` |
| Planning | The harness's sandbox has a private `/dev` with no `/dev/net/tun`, and `sandbox_paths` binds read-only and so without devices; under Devenv the sandbox tests fail | decision | `tun = true` (decision 3); K-1, K-2 | `src/factory/sandbox.rs:717`; `devenv.nix:6`; `src/factory/sandbox_support.rs:39-49` |
| Planning | `factory run`'s start check refuses on the first problem of the whole `CheckReport` | ruling | The key and definition checks are rows of their own, outside it (R-4) | `src/bin/manyhands-cli/dispatcher.rs:645-650` |
| Planning | `factory check` opens only the operator's data directory | ruling | K-5; R-5 | `src/bin/manyhands-cli/dispatcher.rs:2361` |
| Planning | No public read says whether ssh-agent holds a key | ruling | R-7, with the SSH tier's cost | `src/repository/transport/agent.rs:102`, `transport/mod.rs:5` |
| Planning | `queue add` needs an existing `workflow.toml`, and nothing writes `serves` or the statuses | ruling | Departure 2; R-9 | `src/factory/write.rs:403-410` |
| Planning | An agent's `take` queue is not checked against the workflow's queues, and an agent `factory.toml` names that the set does not define is silently idle | settled | The project test checks the queues (A7); K-4's reason names the idle agent | `src/factory/take.rs:151-229`; `src/factory/pause.rs:261` |
| Planning | A worker's extra branch (a document, a commit to the primary) is refused as `ref_changed` | settled | Factory mode forbids them (K-8) | `src/factory/guard.rs:609-627` |
| Planning | Cycle 07b's obligation names Codex's first real sign-in; the owner does not use Codex | settled | Cycle 08b, only if the owner uses Codex | ticket comment of 2026-12-11; decision 4 |
| Research, 2026-12-12 | Seven read-only research passes (predecessor obligations, the factory's code surface, the loop and the skills, the journeys against the code, the check, `tun`, the worker's environment) | settled | Their findings re-checked against the source before use | this document's citations |
