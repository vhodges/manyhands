---
id: 01M9N9C2WCV8P1SW6ZHKQJKYV5
title: 'Wave 07 Cycle 08: This Project''s Factory: Definitions, Skills And Checks'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08: This Project's Factory: Definitions, Skills And Checks

Ticket: vh-pv168 (`01M91AMDW6D69V6X1Z3MVZVDBR`), branch `manyhands/ticket/01M91AMDW6D69V6X1Z3MVZVDBR`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 08 design](../plans/2026-12-12-wave-07-cycle-08-project-factory-design.md). Plan: [Cycle 08 implementation plan](../plans/2026-12-12-wave-07-cycle-08-project-factory-implementation.md). Follow-on: Cycle 08b, vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`).

Status: **approved**, 2026-12-12 (decision 12): revision 3 (Cycle document `6ab5ef73`, design `efd73779`, plan `b156b588`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for Task 1's design checkpoint and the final review (decision 14). Implementation: authorized, 2026-12-12 (decision 16). Named edits E-1 to E-13 are approved, and in advance any edit that only adds this Cycle's names, fields, rows or configuration to what a test pins (decision 13); any other edit to an existing test stops for the owner. Nothing has been run yet. Amended in execution on 2026-12-12 by decision 17 (revision 5: `tun` withdrawn after Task 1's design checkpoint failed; workers skip the real-sandbox tests), not independently reviewed.

Revision history:

- Revision 1 (Cycle document `eca932ad`, design `689cf222`, plan `ad15dbc1`): first draft, after the owner's decisions 1 to 7.
- Revision 2: two independent reviews of revision 1 (source and feasibility: 0 Blocking, 6 Important, 13 Minor; contract, consistency and completeness: 1 Blocking, 11 Important, 17 Minor, 8 owner questions), each finding checked against the source before it was applied, and the owner's decisions 8 to 11. A passphrase key that ssh-agent does not hold reads `ok`, saying that `factory run` will ask (decision 8); the key's state is read fresh, and a host that cannot be read fails (K-3); the check opens the factory's registry as `factory status` does (decision 9); worker clones keep Git from writing a commit-graph (K-12, decision 10); the operating verbs' autonomy (decision 11); the design checkpoint starts nested bubblewrap inside nested pasta, from a harness the sandbox can see (A2); factory mode replaces the rest of the skill for a worker (K-8); the after-setup path and the `tun` wiring are tested (A3, A5); more obligations on Cycle 08b.
- Revision 2 (`1e727ed8`, `f45a6cf8`, `1313fdf7`).
- Revision 3: a scoped re-review of revision 2 (0 Blocking, 2 Important, 11 Minor; every Blocking and Important finding of round 1 resolved in substance), each finding checked against the source before it was applied. The host approvals' reset is named for what it is (K-3); the binary's own setup closure is tested without asking any agent; `factory check`'s `tun` path and K-2's fourth row are tested; K-12 extends an existing worker test; the nested command's mount order; wording. Not independently reviewed.
- Revision 3 (`6ab5ef73`, `efd73779`, `b156b588`) was approved by the owner (decision 12), with the named edits (decision 13), the execution method (decision 14), the gate's SSH tier (decision 15) and implementation authorized (decision 16).
- Revision 4: the approval's edits only: decisions 12 to 16 and the status lines. Not independently reviewed.
- Revision 5, in execution: decision 17. Task 1's design checkpoint failed (no Manyhands sandbox that uses the network can start inside any bubblewrap sandbox, `/dev/net/tun` or not), so `tun` is withdrawn: K-1, K-2, departure 3, A1 to A3, design Parts A and B, R-1 to R-3, R-20 and the named edits that served them (E-1 to E-4, E-10 to E-12), and plan Tasks 1 and 2. Workers run tests with `MANYHANDS_REQUIRE_SANDBOX=0`, so the real-sandbox tests skip there (K-10); K-6, K-11, the Known Limits, Cycle 08b's obligations and the golden's count are amended. Not independently reviewed.

## Purpose And Authority

This is the eleventh Cycle of Wave 07. Cycles 01 to 07b built the factory: ticket fields, definitions and their approval, the guard and the approval check, the dispatcher, the sandbox, the harnesses and their logins (07b merged at `7528507c`). Nothing in this repository uses it yet. This Cycle lands what this project's own factory needs before it can run a ticket: `factory check`'s definition and key checks, which Cycle 07b left to it; worker clones that keep Git from writing what the pack refuses; this project's definitions; a factory mode in the working-on-a-ticket skill; the `manyhands-factory` skill; and AGENTS.md's rules for factory workers. Cycle 08b (vh-w8n63) then sets up the factory on the owner's machine, works this project's tickets through it, demonstrates the PRD's journeys and retires `scripts/ticket-loop` (decision 1).

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycles 03 to 07b amend it: decisions 9, 10, 16, 17 and 18; sections "Definitions", "The factory directory", "The dispatcher", "Workers" (the sandbox, and Cycle 07's and 07b's amendments), "Safety rails, notices and operating commands" (`factory check`, and Cycle 07's and 07b's amendments), "Skills and documents", "Related tickets", "Suggested Cycles" and "Required evidence".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.4: `MH-FACTORY-001` (this project's workflow as configuration, offered as an example to copy), `MH-FACTORY-002`, `MH-WORKFLOW-001`, `MH-WORKFLOW-002` (what keeps an approval, which the closer's steps follow), `MH-WORKFLOW-003`, `MH-AGENT-001`, `MH-AGENT-002`, `MH-AGENT-003` (a hub's prompts can stay generic), `MH-OPS-003` (the self-check) and `MH-TRUST-001` (a passphrase key unlocked once at start, or from an SSH agent).
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. The Cycle documents this Cycle builds on and their obligations on it: Cycle 07b (document `01M9JY3DV8BSM0BKMG35XHZYMT`: its obligations on Cycle 08 and its decisions 6, 15 and 21; its comment on this ticket of 2026-12-11); Cycle 07 (document `01M9EHCY4KG9R1P69EP608BCEQ`: its scope line for Cycle 08, "with `nix_daemon = true` if its workers use Devenv", and its decisions 10 and 23); Cycle 06 (its decisions 4 and 5, noted on this ticket on 2026-12-08); Cycle 04 (its exclusion of this project's definitions and the `manyhands-factory` skill).
6. The [CLI contract](../RFC/cli-contract.md), which this Cycle amends (design D-4).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04, with the dated amendments of Cycles 03 to 07b |
| Ticket branch holds current main | `origin/main` `2ea99834` merged into the branch as `020e4c53` on 2026-12-12 (merged, not rebased; published). Task 0 merges main again |
| Dependencies | Cycles 02, 06, 06b, 06c, 07 and 07b, closed and merged (07b at `7528507c`). vh-pv168 is ready |
| Shared files | Cycle 07's and 07b's `src/factory/{config,sandbox,stage,host,check,login,worker}.rs` and their tests; the CLI's `dispatcher.rs` and its tests; `src/repository/keys/` and `src/repository/transport/agent.rs`; the `factory_check` schema and golden; `docs/RFC/cli-contract.md`; the skills in `skills/` and `.agents/skills/`, and `tests/cli/skills.rs` |
| Parallel work | none planned on these files. vh-vcc7m (descriptors before `prepare` and `pack`), vh-bd835 (a cgroup per sandbox), vh-2twr9 (a factory close that cannot be abandoned) and vh-a094c (the guard and a ticket on the primary) are open and unscheduled; none is needed here, and vh-a094c does not touch tickets made with `ticket create` |
| Dependents | Cycle 08b (vh-w8n63) |
| Deployments | none: no factory directory on any machine, and no `.manyhands/factory/` in this repository |
| Closure of a branch that adds `.manyhands/factory/` | allowed: a close and a sync validate only `docs/**.md`, `.manyhands/tickets/**.md`, `.manyhands/comments/**.md` and files whose front matter says `manyhands_managed: true` (design F-20), which the definition files are not |
| Tools on the planning machine | bubblewrap 0.12.0 on `PATH`, pasta and `ip` through Devenv, `/dev/net/tun` present; Claude Code 2.1.291, Codex 0.154.0 and OpenCode on `PATH`; the planning account is a trusted Nix user (`trusted-users = root vhodges`), so `nix_daemon = true` would refuse here |

## Scope

1. **`tun`** (K-1, K-2; decision 3): withdrawn by decision 17.
2. **`factory check`'s key and definition checks** (K-3 to K-6; decisions 6, 8 and 9, Cycle 07b's decision 6).
3. **This project's definitions** (K-7; decisions 4 and 5): `.manyhands/factory/workflow.toml` and the implementer, reviewer and closer agents.
4. **Factory mode** in the working-on-a-ticket skill (K-8).
5. **The `manyhands-factory` skill** (K-9; decision 11).
6. **AGENTS.md's rules for factory workers** (K-10; decisions 2 and 5).
7. **The document amendments** (K-11; design D-1 to D-6).
8. **Worker clones without Git's own maintenance** (K-12; decision 10).

## Explicit Exclusions And Downstream Obligations

Not this Cycle's (decision 1): the factory's account, its `factory.toml`, `factory setup`, the factory's key and its access to the Git host, `factory login`, `factory approve` of these definitions, any real run, the PRD's journeys, the hub and its second repository, Cycle 07b's measurements, retiring `scripts/ticket-loop` and loop mode, vh-0ry0a and vh-0tcrp. Also not this Cycle's: a cgroup per sandbox (vh-bd835), closing inherited descriptors (vh-vcc7m), abandoning a stopped factory close (vh-2twr9) and the guard's limit for a ticket on the primary (vh-a094c).

**Obligations on Cycle 08b** (vh-w8n63):

1. Set up this project's factory on the owner's machine under the account of decision 2, with `nix_daemon = true`, the `home_sources` of Cycle 07b's obligation 2, a `run_timeout_minutes` that fits the implementer's checks (AGENTS.md's SSH targets alone take about 1 h 36 min here; the default is 180), and the worker roster of Cycle 06's decision 4 with names without spaces (a worker's name is in its clone's, `CARGO_HOME`'s and `CARGO_TARGET_DIR`'s paths, U-5); approve this Cycle's definitions there with `factory approve --digest` (they land by this Cycle's close, not by a definition write: departure 2).
2. Its first real runs settle U-2 to U-5 and Cycle 07b's measurements: its U-2 (Claude's exit when a usage limit ends a run) and the `rate_limit_event` rule; whether each harness's events and rate-limit patterns match what it prints, and its decision 15 (a forged error event) on what the runs show; how long an exported ChatGPT login lasts in OpenCode (its decision 21); Codex only if the owner uses it. In a worker the real-sandbox tests skip (decision 17), and tests that probe the host outside any sandbox (such as `factory::stage_tests::the_probe_sees_the_host`) run inside the harness's own namespace and filter: the first real runs show which of the fast tier's tests a worker can pass.
3. Before the hub journey, make the prompts serve a second repository: the prompts name this repository's skill by path (R-12), which `MH-AGENT-003` wants generic for a hub; either the served repository carries the skill, or the prompts fall back to its own instructions. Add `serves` to `workflow.toml` if this repository is the hub (no command writes `serves`: departure 2).
4. Remove loop mode, `scripts/ticket-loop`, the loop's half of AGENTS.md's sandbox-test sentence, AGENTS.md's Dogfooding Workflow exception for the skill's loop and the operations reference's loop exception, once this project's tickets have run through the factory.
5. Revisit R-13 (factory mode files no tickets) once a real run shows a worker's `ticket create` passing the guard.

## Departures From The RFC And The Ticket

1. **The Cycle is split** (decision 1). The RFC's suggested Cycle 8 and the ticket's scope included the first real tickets, the journeys, the hub and retiring the script; they are Cycle 08b's, and so is the RFC's required evidence. The dispatcher runs only the definitions on the published primary, and a worker follows the skills on the ticket branch it is given, which is cut from the primary: both must be on main before any real run, and this Cycle's branch reaches main only when it closes.
2. **The definitions land as files with this Cycle's close**, not through `agent add` and `queue add`. `queue add` refuses when `workflow.toml` is absent (`path_not_found`, `src/factory/write.rs:403-410`), and no command writes `statuses`, `approval`, `reserved_fields`, `actions` or `serves`. So they are not approved by a write: Cycle 08b approves them with `factory approve --digest` on the owner's machine, which `MH-AGENT-002` allows.
3. *Withdrawn by decision 17.* **The harness's sandbox may get a device** (decision 3). The RFC's sandbox mounts the system read-only and gives a private `/dev`; with `tun = true` the harness's sandbox, and only it, also gets the host's `/dev/net/tun`. Ruling 10-3 of Cycle 07 gave the loop's box the same device.
4. **`factory check` reads the factory's own data after setup** (decision 9). The RFC's amendments say it needs no `factory setup` and creates nothing under the factory directory. Before setup that still holds. Once `<factory>/data/manyhands.sqlite3` and `<factory>/store.sqlite3` exist, it opens them as `factory status` does, which migrates and audits a registry an older build wrote (K-5).
5. **Factory mode is added beside loop mode.** The RFC says loop mode is replaced; it also says the script and loop mode are removed once this project's tickets run through the factory. Both go in Cycle 08b; until then the skill has three modes.
6. **Two check states widen.** Cycle 07b's `skipped` means a check whose prerequisite did not pass and `missing` a tool, program or login not found; here `skipped` also means "the factory is not set up" and `missing` also "no key is selected" and "the repository's clone is missing" (K-3, K-4).

## Required Contract

K-1. *Withdrawn by decision 17.* (The `tun` setting.)

K-2. *Withdrawn by decision 17.* (The `tun` probe.)

K-3. **The key check.** After the harness and login checks, `factory check` adds one check, `key`, of the factory's own data directory (`<factory>/data`), from local state only, without a prompt and without the network. Its state is that of the first row that holds, in this order; its reason names a repository by its `factory.toml` name, never a path:

| Finding | State | Reason |
| --- | --- | --- |
| the factory is not set up (K-5) | `skipped` | the factory is not set up: run factory setup |
| the factory's records cannot be read | `failed` | the factory's records could not be read |
| no key is selected | `missing` | no key is selected: run factory setup --key |
| the selected key's file is not a file now (removed, or a folder) | `failed` | the selected key cannot be read |
| for a repository of `factory.toml` that the survey does not skip: its publication host cannot be told (no publication remote, an endpoint that is not SSH, a pin that cannot be read) | `failed` | the publication host of <repository> could not be read |
| such a repository's host has no pin | `failed` | the host of <repository> is not approved: run factory setup |
| the host approvals were reset (the registry's reapproval marker, which a replaced registry sets for every pin) | `failed` | the factory's host approvals were reset: approve each host again |
| otherwise, the key has no passphrase | `ok` | the key needs no passphrase, and every repository's host is approved |
| otherwise, ssh-agent holds the key | `ok` | ssh-agent holds the key, and every repository's host is approved |
| otherwise (the key may have a passphrase and ssh-agent does not hold it) | `ok` | factory run will ask for the key's passphrase once, at its terminal; every repository's host is approved (decision 8) |

"Not a file now" is judged at check time, not from the registration; a survey that cannot be read makes `key` read "the factory's records could not be read" too; "may have a passphrase" is the transport's own judgement; "ssh-agent holds it" asks the agent of the shell that runs the check, as `factory run` started from that shell would.

K-4. **The definitions checks.** After `key`, one check per `[[repository]]` of `factory.toml`, in its order, named `definitions:<name>`, read as `factory status` reads them (the survey at the published primary last fetched, with the runnable harnesses), without the machine's lock and without the network:

| Finding | State | Reason |
| --- | --- | --- |
| the factory is not set up (K-5) | `skipped` | the factory is not set up: run factory setup |
| the factory's records cannot be read | `failed` | the factory's records could not be read |
| the repository is skipped because its clone is missing | `missing` | its clone is missing: run factory setup |
| it is skipped for any other reason (not registered, clone changed, CI rule not confirmed, not set up, pull-request mode, recovery required) | `failed` | the reason in plain words |
| at least one agent of `factory.toml` serves it | `ok` | served by <agents>; and, when there are any, the agents paused for it with their reasons, and the agents `factory.toml` names that its definitions do not define |
| no agent serves it | `failed` | each agent paused for it with its reason (a definition waiting for approval, an invalid or hidden definition, a workflow problem, a harness this machine cannot run, a conflict), or that no agent of `factory.toml` is defined for it |

K-5. **Before and after setup.** The factory is set up when `<factory>/data/manyhands.sqlite3` and `<factory>/store.sqlite3` are both files. Before that, `key` and every `definitions:<name>` are `skipped`, and `factory check` still creates nothing under the factory directory. After it, the check opens the factory's data directory and store as `factory status` does (decision 9): the open migrates and audits a registry an older build wrote; the check takes no lock, fetches nothing and writes no record of its own. It never opens the operator's own data directory for these checks.

K-6. **`ready`.** `ready` is true when every sandbox check is `ok`, at least one harness has every one of its own checks `ok` (Cycle 07b), and, once the factory is set up, `key` is `ok` and at least one `definitions:<name>` is `ok`. `factory run`'s start check is unchanged: the key and definition checks never stop it.

K-7. **This project's definitions.** `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/{implementer,reviewer,closer}.md` (design Part F), forming one valid set:

| | Workflow |
| --- | --- |
| Statuses | `open`, `implementing`, `waiting`, `review_ready`, `changes_requested`, `review_passed`, `merge_approved`, `merge_ready` |
| Approval | `merge_approved` |
| Reserved | `priority` (with `queue`, `assignee` and the worker record, always) |
| Queue | `implementation`, owned by `Vince Hodges <vince@imbas.ca>`, who is notified for a ticket with no assignee |
| Actions | `waiting` and `review_passed` notify; `merge_ready` closes |
| `serves` | none (Cycle 08b's) |

| Agent | Harness, model | May set | Takes, from the `implementation` queue |
| --- | --- | --- | --- |
| `implementer` | `claude`, `sonnet` | `implementing`, `waiting`, `review_ready` | `open`, `implementing` and `changes_requested`; `waiting` once the dispatcher has seen a person's comment since this agent's last run on it |
| `reviewer` | `opencode`, `openai/gpt-6.2-sol` | `review_passed`, `changes_requested` | `review_ready` |
| `closer` | `claude`, `sonnet` | `merge_ready`, `changes_requested` | `merge_approved` |

Each prompt names the role, the ticket, the worktree, AGENTS.md and the skill file by its path, and the signature line (K-8).

K-8. **Factory mode.** The working-on-a-ticket skill gains a section "Factory mode", for a worker whose prompt says so, beside its normal mode and loop mode. In factory mode only that section applies: the skill's numbered steps, loop mode, "Never" and "Last line of every run" do not. It states every rule of design Part G, each true of the guard and the worker's sandbox, or marked as this project's own rule: where the worker is and which `--repo` it passes; that it writes the ticket's status and its comments only through the CLI, minting each comment's ID with `id new`, and its work only as commits on the ticket's branch; what it must never do; to set only its role's statuses; to commit before it stops; that its result is the ticket's status and its comments, the last of a run saying the result, the evidence and what is next; the signature line; and the three roles' steps. The checks each role runs are AGENTS.md's (K-10), which the section names and does not restate.

K-9. **The `manyhands-factory` skill.** A twelfth user-facing skill, in `skills/` and, with the same text, in `.agents/skills/`, listed in the overview's "Which skill next" table and the README: the factory's definitions (files, keys, conditions, placeholders) and how to read, write and approve them, including that a definition write on the factory's machine approves what it wrote when the file it replaced was absent or the approved version (RFC decision 10, as Cycle 04 narrowed it); this project's workflow as an example to copy (`MH-FACTORY-001`); the local settings; the operating commands and who runs each (decision 11); how a person approves (a status change published from their own clone); the rule never to run Git, or anything, in a worker's folder or the factory's clones; never to register the factory's clones in one's own data directory; and the codes. Every command in it is catalogued, every JSON example matches its input schema, and every link stays inside the skills (`tests/cli/skills.rs`); the operating verbs join the autonomy columns (`references/autonomy.md`, edited in each tree, and the test's `AUTONOMY`).

K-10. **AGENTS.md for factory workers.** A section that says what changes in a worker (decisions 2, 5 and 17): follow the skill's factory mode; the Dogfooding Workflow and "Working on a ticket" do not apply; Cargo still runs through Devenv, with the Nix daemon the factory gives workers; tests run with `MANYHANDS_REQUIRE_SANDBOX=0`, because no Manyhands sandbox can start inside a worker's, so the real-sandbox tests skip there and the run's evidence names them; a ticket that changes the factory's sandbox code has those tests run outside the factory before its approval; the checks each role runs; no native CI and no push. AGENTS.md's sentence that the loop's box runs the sandbox tests with `/dev/net/tun` is corrected: they cannot start there either.

K-11. **Amendments** (design D-1 to D-6): the RFC's `factory check` text and its Workers section (worker clones' settings; a worker cannot start a sandbox of its own); the CLI contract's `factory check` row; the RFC's "Skills and documents"; the Wave document's Cycle 08 and 08b sections.

K-12. **Worker clones without Git's own maintenance** (decision 10). `prepare_worker` sets the clone's `gc.auto` to 0 and its `maintenance.auto`, `gc.writeCommitGraph` and `fetch.writeCommitGraph` to false, as `factory setup` does for the factory's clones, so that Git never writes the commit-graph the pack refuses on its own during a run.

## Acceptance And Exit Evidence

| ID | Requirement | Proof | Result |
| --- | --- | --- | --- |
| A1 | K-1 (withdrawn, decision 17) | `factory::config_tests::{the_settings_parse, harnesses_and_sandbox_paths}` (E-1); `factory::sandbox_tests::the_arguments` rows with `tun` on for each shape (E-2) | withdrawn (decision 17): Task 1's work reverted uncommitted; no `tun` in the code |
| A2 | K-1's purpose (U-1; withdrawn, decision 17: the checkpoint failed, ledger) | `factory::host_tests::a_nested_sandbox_needs_tun` (real, test first, design checkpoint): a harness the sandbox can see starts pasta, and bubblewrap inside it, refused without `tun` for want of the device and started with it | withdrawn (decision 17): failed at the design checkpoint under Devenv with `bwrap: setting up uid map: Operation not permitted`; root cause in the ledger's Design checkpoint |
| A3 | K-2 (withdrawn, decision 17) | `factory::check_tests::the_tun_probe` (real: the probe's finding when the device is missing with `tun` on and when it is there with `tun` off, and the full check with `tun` on); the pinned probe lists (E-3, E-4, E-8); the binary's `the_production_sandbox_check_names_only_the_check_that_failed` (E-11) and `check_is_given_the_sandbox_paths_the_configuration_names` (E-12): the configuration reaches the start check's input, the host's settings and `factory check`'s input | withdrawn (decision 17): the probe lists, E-11 and E-12 unchanged |
| A4 | K-3 | `repository::keys::registry::tests::the_selected_key_readiness` (fresh state, a `FakeAgent` on Unix); `repository::read::credentials::tests::the_publication_authorities`; `factory::check_tests::the_setup_checks` (unit table) | passed: each test red (not compiling), then green by exact name (Tasks 3 and 4); fast tier at `6d78451b` |
| A5 | K-4 to K-6 | `factory::check_tests::the_setup_checks`; `factory::check_tests::the_setup_facts_are_gathered` (a factory's data, store and clone in temporary directories); the binary's `check_reports_the_setup_checks_once_set_up` and `the_setup_rows_read_the_factory_s_own_data` | passed: the two library tests (Task 4) and the binary's two new tests with E-5 to E-7 (Task 5, 6 passed); fast tier at `6d78451b` |
| A6 | K-5 before setup | `tests/cli/factory.rs::factory_check_without_the_tools` and its golden (E-8); the binary's `check_answers_before_it_runs_and_reports_what_the_checks_found` (E-5): nothing created | passed: the golden regenerated at 25 rows, `key` last and skipped (Task 5); rerun after the fix wave (1 passed); E-5 passed |
| A7 | K-7 | `factory::project_tests::this_projects_definitions` reads the committed files as one valid set and checks K-7's tables, the queues the agents take from, and that the skill has the section the prompts name | passed: red with no files, then green (Task 8); rerun after the fix wave |
| A8 | K-8, K-10 | the final review reads the skill's factory mode and AGENTS.md against design Part G, the guard (`src/factory/guard.rs`) and the sandbox | passed: read by the final review (Opus 5.5); ruling F-1 widened AGENTS.md's rule to any ticket that changes `src/factory/` or the CLI's factory commands; fix wave clean |
| A9 | K-9 | every test of `tests/cli/skills.rs`, by name (E-9) | passed: all eight `skills::` tests by exact name (Task 9); rerun after the fix wave with `inventory::` and `recovery_tables::` (20 passed) |
| A10 | K-11 | the amendments' diffs, each count and name grepped from the source | passed: six dated amendments, 12 lines, review clean (Task 10); the RFC's Workers amendment aligned with ruling F-1 in the fix wave |
| A11 | K-12 | `factory::worker_tests::the_clone_is_local_only_and_commits_as_the_worker`, extended with the four settings (E-13) | passed: red (`gc.auto` not found), then green, with the other callers of `prepare_worker` (Task 6) |
| A12 | AGENTS.md's gates | the static gates; the fast tier under Devenv; every SSH-harness target (the change reaches `src/repository/keys/` and `src/repository/transport/`); `git merge-tree --write-tree HEAD origin/main` clean | passed at `6d78451b`: static gates clean; fast tier 7,249 passed, its 4 failures the desktop scheduler tests known to fail under load, which passed alone; all eleven SSH targets green; merge-tree clean against `140682f3` (ledger, Gate runs) |
| A13 | Review | the final whole-branch review on the most capable model, with a security lens on K-3 and K-12; one fix wave; its scoped re-review | passed: ready with fixes, no Critical, 1 Important (F-1), 8 Minor; one fix wave of ten documentation fixes; its scoped re-review found all ten addressed |
| A14 | Closure | the owner's approval; status `done`; `ticket close` | passed: approved by the owner on 2026-12-12; status `done`; closed and merged at `9bddbe1a` |

## Product-Owner Decisions

1. **Split the Cycle** (2026-12-12). This Cycle builds and lands `factory check`'s definition and key checks, the `tun` setting, this project's definitions, factory mode, the `manyhands-factory` skill and AGENTS.md's worker rules, and closes normally. Cycle 08b (vh-w8n63, filed the same day, depending on this Cycle) writes the factory's local settings, sets it up, signs the harnesses in, approves the definitions, works this project's tickets through it, demonstrates the PRD's journeys and the hub, takes Cycle 07b's measurements, retires the loop and proposes closing vh-0ry0a. Rejected: one Cycle whose prompts carry factory mode's rules until the skill lands (the journeys would not exercise the skill), and a child ticket (the same work outside the Wave's Cycle list).
2. **The factory runs as its own unprivileged account** (2026-12-12). On the owner's machine, under an account that the Nix daemon does not trust, which the owner sets up from the NixOS flake on their laptop; its `factory.toml` says `nix_daemon = true`, and its workers run Cargo through Devenv as AGENTS.md says. Rejected: removing the owner's account from `trusted-users`, and workers that source an exported Devenv environment without the daemon. The account and its settings are Cycle 08b's.
3. **`/dev/net/tun` by an opt-in setting, `tun = true`** (2026-12-12). A boolean in `factory.toml`, off by default, binding the device into the harness's sandbox only, with a `factory check` probe and a security-focused review. Accepted cost, as Cycle 07's ruling 10-3: an agent can make tun devices in network namespaces it owns, and attach to a persistent tun or tap device that the factory's account owns (none, with a dedicated account). Rejected: a `devices` list (any device), and workers that skip the sandbox tests. Superseded by decision 17.
4. **The agents' harnesses and models** (2026-12-12). Implementer: Claude Code, Sonnet. Reviewer: OpenCode with the owner's ChatGPT login, SOL 6.2 (`openai/gpt-6.2-sol` in OpenCode's list on the planning machine). Closer: Claude Code, Haiku or Sonnet (Sonnet here: R-10). OpenCode implementers on DeepSeek Flash 4.1 may be added soon, so the implementer's instructions are the role's, not one agent's (R-19).
5. **Each role's checks, narrowed as AGENTS.md allows** (2026-12-12). The implementer, at `review_ready`: the static gates across the whole tree, the tests relevant to its change (AGENTS.md's narrowed fast tier for a ticket worked with the working-on-a-ticket skill) and the SSH targets AGENTS.md's table selects by path. The reviewer: reads the diff and the implementer's evidence, and reruns by exact name only what it doubts. The closer: the static gates and `git merge-tree`, and the relevant tests again only if the primary brought code since the review. The full suite and native CI run after merge.
6. **`factory check`'s new checks are local and count in `ready`** (2026-12-12): K-3 to K-6. Rejected: rows that leave `ready` as it was, and a host probe over the network.
7. **The planning documents are managed documents** (the owner's standing preference of 2026-11-25, first applied to Wave 06 Cycle 02): the Cycle document, design and plan are Manyhands documents with their own branches, saved and published with `document save` and `item sync` so that the owner reviews them in the desktop, and promoted with the owner after approval. The execution ledger stays on the ticket branch.
8. **A passphrase key that ssh-agent does not hold is `ok`** (2026-12-12, at review): `key` says that `factory run` will ask for the passphrase once, at its terminal, as `MH-TRUST-001` and the RFC's dispatcher allow. `ready` does not promise an unattended start. Rejected: `failed`, which would make a working factory read not ready.
9. **The check opens the factory's registry as `factory status` does** (2026-12-12, at review): the open migrates and audits a registry an older build wrote; a Known Limit says to run the check with the build that runs the factory. Rejected: a read-only open that refuses a registry needing migration (a new open path in the registry code).
10. **Worker clones keep Git from writing a commit-graph, in this Cycle** (2026-12-12, at review): K-12. Cycle 08b's runs rest on it; a run whose clone Git maintained on its own would be refused for a reason the agent did not cause. Rejected: a follow-up ticket.
11. **Who runs each operating command** (2026-12-12, at review): an agent runs alone `factory check`, `factory status`, `factory follow`, `factory run --dry-run`, `factory approve` without a digest and the `agent` and `queue` reads; shows and waits before `factory stop` (with or without `--now`) and `factory clear`; and hands to the person `factory setup`, `factory login` and `factory run` (starting it is the operator's standing consent to publish, PRD decision 2), as `factory approve --digest` already is. Rejected: letting an agent start the factory after the owner's OK in a conversation.
12. **The documents are approved** (2026-12-12): revision 3 of the Cycle document, the design and the plan.
13. **The named test edits are approved** (2026-12-12): E-1 to E-13, and in advance any edit that only adds this Cycle's names, fields, rows or configuration to a list, literal, table or test-written file a test pins; any other edit to an existing test stops for the owner.
14. **Execution is subagent-driven** (2026-12-12): implementers on Sonnet 5.5 at high effort, and the most capable model for Task 1's design checkpoint and the final review.
15. **The gate runs every SSH-harness target once** (2026-12-12), as AGENTS.md's table requires for a change that reaches `src/repository/keys/` and `src/repository/transport/` (R-7), on top of the fast tier.
16. **Implementation is authorized** (2026-12-12).
17. **`tun` is withdrawn, and workers skip the real-sandbox tests** (2026-12-12, at Task 1's design checkpoint). With `/dev/net/tun` a nested pasta starts, but the bubblewrap it starts cannot map its user namespace (`bwrap: setting up uid map: Operation not permitted`): inside any bubblewrap sandbox `no_new_privs` holds, and pasta's command keeps only pasta's own three capabilities. No Manyhands sandbox that uses the network starts inside a worker's, or inside the loop's box (the execution ledger's Design checkpoint), and the real-sandbox tests' shared start check needs one, so in a worker every real-sandbox test skips. Workers run tests with `MANYHANDS_REQUIRE_SANDBOX=0` and name the skipped tests in their evidence; a ticket that changes the factory's sandbox code has those tests run outside the factory before its approval; AGENTS.md's loop sentence is corrected. Rejected: keeping `tun` with the same rule (a device nothing here uses), and pausing to research a nested sandbox. This supersedes decision 3.

## Known Limits

- **The key check sees the checking shell's ssh-agent.** A dispatcher started from another shell may have another agent, or none.
- **The key check cannot tell a key the host refuses, or a host whose key changed since its pin**: both need the network (decision 6).
- **The key check reads "may have a passphrase" broadly**: an unencrypted key that is not in OpenSSH's format, an RSA key that ssh-agent holds (the agent query knows Ed25519 and ECDSA keys) and a key file that is there but cannot be opened read as keys `factory run` will ask about; the row is `ok` (decision 8), and `factory run` then stops on a file it cannot open.
- **The key check cannot tell a host whose approval the registry's reset voided from one never approved** beyond the reset's own reason: the reapproval marker covers every pin at once.
- **After setup, `factory check` migrates the factory's registry as `factory status` does** (decision 9): run it with the build that runs the factory.
- **A worker cannot start a Manyhands sandbox inside its own** (decision 17): the real-sandbox tests skip in a worker, so the factory does not test changes to its own sandbox; those tests run outside it.
- **Factory mode files no tickets** (R-13): a worker names follow-up work in its comment, and a person files it.
- **No real run in this Cycle.** Devenv in a worker, the rest of the fast tier there, the harnesses reading the skill and the models' names under the factory's logins (U-2 to U-5), and Cycle 07b's open measurements, are Cycle 08b's.
- **Loop mode stays until Cycle 08b** (departure 5).

## Open Questions

None. The approval's asks were answered by decisions 12 to 16.

## Notes For Other Records At Approval

- A comment on Cycle 08b's ticket (vh-w8n63) with its obligations above and this Cycle's decisions that bind it (2, 4, 8, 11, 17).
- The Wave 07 document's Cycle 08 section and a new Cycle 08b section (D-6), saved and promoted with the owner.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-12 | The dispatcher runs only the definitions on the published primary, and a worker follows the skills of the ticket branch it is given, cut from the primary; this Cycle's branch lands only at its close | decision | Split (decision 1); departure 1 | RFC decision 9 and "Which tip"; `src/factory/run.rs:1487-1492` |
| Planning | The planning account is a trusted Nix user, so `nix_daemon = true` refuses (Cycle 07's decision 10), and a worker without the daemon cannot run Devenv | decision | A dedicated account (decision 2) | `/etc/nix/nix.conf`; `src/factory/check.rs:827-845` |
| Planning | The harness's sandbox has a private `/dev` with no `/dev/net/tun`, and `sandbox_paths` binds without devices; under Devenv the sandbox tests fail | decision | `tun = true` (decision 3); K-1, K-2 | `src/factory/sandbox.rs:717`; `devenv.nix:6`; `src/factory/sandbox_support.rs:39-49` |
| Planning | `factory run`'s start check refuses on the first problem of the whole `CheckReport` | ruling | The key and definition checks are rows of their own, outside it (R-4) | `src/bin/manyhands-cli/dispatcher.rs:645-650` |
| Planning | `factory check` opens only the operator's data directory | ruling | K-5; R-5 | `src/bin/manyhands-cli/dispatcher.rs:2361` |
| Planning | No public read says whether ssh-agent holds a key | ruling | R-7, with the SSH tier's cost | `src/repository/transport/agent.rs:102`, `transport/mod.rs:5` |
| Planning | `queue add` needs an existing `workflow.toml`, and nothing writes `serves` or the statuses | ruling | Departure 2; R-9 | `src/factory/write.rs:403-410` |
| Planning | An agent's `take` queue is not checked against the workflow's queues, and an agent `factory.toml` names that the set does not define is silently idle | settled | The project test checks the queues (A7); K-4's reason names the idle agent | `src/factory/take.rs:151-229`; `src/factory/pause.rs:261` |
| Planning | A worker's extra branch (a document, a commit to the primary) is refused as `ref_changed` | settled | Factory mode forbids them (K-8) | `src/factory/guard.rs:609-627` |
| Planning | Cycle 07b's obligation names Codex's first real sign-in; the owner does not use Codex | settled | Cycle 08b, only if the owner uses Codex | ticket comment of 2026-12-11; decision 4 |
| Research, 2026-12-12 | Seven read-only research passes (predecessor obligations, the factory's code surface, the loop and the skills, the journeys against the code, the check, `tun`, the worker's environment) | settled | Their findings re-checked against the source before use | this document's citations |
| Review round 1, source and feasibility (revision 1) | 0 Blocking, 6 Important, 13 Minor | settled | All applied in revision 2 or recorded as Known Limits and 08b obligations; the one that changed behaviour went to the owner (decision 10) | revision 2 |
| Review round 1, contract, consistency and completeness (revision 1) | 1 Blocking, 11 Important, 17 Minor; 8 owner questions | settled | The Blocking finding (a passphrase key at a terminal read not ready, against `MH-TRUST-001`) became decision 8; questions 2 and 3 became decisions 9 and 11; the rest applied, or settled by the source (questions 4 to 8) | revision 2 |
| Review round 1 | The key's stored source state is written at registration, so a key file removed or added since is misread | ruling | Read fresh at check time (R-21) | `src/repository/keys/registry.rs:1010-1013`, `:897` |
| Review round 1 | The nested-sandbox test's script would live in a folder the sandbox does not mount, and pasta alone is not what the sandbox tests need | ruling | A `/bin/sh -c` harness with absolute paths, nested bubblewrap inside pasta, and the device named in the refusal (A2) | `src/factory/host_tests.rs:226-235`, `:378-383`; `src/factory/sandbox.rs:718` |
| Review round 1 | Factory mode left the rest of the skill (pushing, a PR, self-review, the last line) in force for a worker | ruling | K-8: only the section applies | `.agents/skills/working-on-a-ticket/SKILL.md` |
| Review round 1 | Worker clones lack the settings that keep Git from writing a commit-graph, which the pack refuses | decision | K-12 (decision 10) | `src/factory/worker.rs:266-300`; `src/factory/setup.rs:940-948`; `src/factory/pack.rs:612-620` |
| Review round 1 | A close might refuse a branch that adds `.manyhands/factory/` | settled | It does not: only canonical paths and declared-managed files are validated | `src/repository/integration/validate.rs:486-573` |
| Review round 2, scoped re-review (revision 2) | 0 Blocking, 2 Important, 11 Minor; round 1's Blocking and Important findings resolved in substance | settled | All applied in revision 3, which has not been independently reviewed | revision 3 |
| Review round 2 | `reapproval_required` is the registry's one reset marker, set when a corrupt registry is replaced, not a host whose key changed | ruling | K-3's reason names the reset | `src/repository.rs:5654-5672`; `src/repository/read/credentials.rs:298-312` |
| Review round 2 | The binary's setup closure opens the service from `SSH_AUTH_SOCK`, so its test could ask the developer's agent | ruling | The test's factory selects no key or an unencrypted one, so no agent is asked (design Testing) | `src/repository.rs:5870` |
| Execution, Task 1's design checkpoint (U-1) | With `/dev/net/tun`, a nested network-using sandbox still cannot start: the inner bubblewrap cannot map its user namespace under the outer one's `no_new_privs` | decision | `tun` withdrawn; workers skip the real-sandbox tests (decision 17) | execution ledger, Design checkpoint; `src/factory/host.rs:2112` (`sandbox_starts` starts both shapes) |
