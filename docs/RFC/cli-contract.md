---
title: "CLI Contract RFC"
date: 2026-10-05
status: approved
author: "Vince Hodges <vhodges@gmail.com> && Codex"
manyhands_managed: true
manyhands_kind: document
id: "01M46S07YFTWMB56ZFSS00BKMN"
---

# CLI Contract RFC

## Status and goals

This approved RFC specifies `manyhands-cli` for people, agents and CI. It implements
`MH-CLI-001` and the equivalent repository, credential, content, discussion,
index and collaboration operations in [PRD v0.5](../PRD/mvp.md), subject to the
[architecture RFC](mvp-rfc.md). The product owner approved it on 2026-10-05;
Wave/Cycle planning and implementation gates still apply.
The [runtime RFC](application-runtime-and-polling.md) owns polling and session
lifetime; the [desktop RFC](desktop-information-architecture-and-editor.md)
defines the graphical counterpart. Remaining feasibility and verification gates
are in the [review register](wave-03-rfc-review.md).

The CLI is a headless adapter over shared domain services. It runs without a
display or the `desktop` feature, never launches system Git as its backend,
and provides no daemon mode or resident background polling/indexing. A
no-argument call prints concise help and exits zero, preserving the skeleton
smoke-test intent.

Amended 2026-12-25 by vh-vsfbp (follow-on to vh-hyksw, decision 9 of `docs/plans/2026-11-07-remote-history-repair-design.md`): a `busy` result that another operation's reservation caused names its holder, additively, in `recovery`, after the actions it offered before: `operation.show` with the `operation_id` of the active remote operation, and `request.cancel` with the `request_id` of the request whose unfinished record holds it, when one does. Nothing is added when the reservation is the result's own or cannot be read. The refused request's own `request.retry` stays first. In human mode `request.retry` is no `next:` line, since it is not a verb: it is the line `hint: send request <id> again with its original command and input`. For a `busy` result `operation.show` and `request.cancel` print as runnable commands (`next: manyhands-cli operation show --repo <root> --operation-id <id>`, `next: manyhands-cli request cancel --request-id <id>`). The holder is cancelled, then sent again with its original command and `--request-id`, which ends it cancelled and releases the reservation.

Amended 2026-12-08 by Wave 07 Cycle 06 (vh-eqzn3; the Cycle document's K-10, K-13 and decision 11, and the Cycle's design D-2): `factory run` is the first resident command, a foreground process that runs until it is stopped, on Linux only. The sentence above is read of every other command: nothing else starts a daemon, a scheduler or a background poll, and `factory run` leaves nothing running when it ends. Its output, its refusals before it starts and its prompts are in [`factory run`](#command-taxonomy) and in the two amendments under "Consent and noninteractive input" and "JSON v1 and human output" below.

## Invocation and target resolution

```text
manyhands-cli [--json] [--non-interactive] <resource> <verb>
    [--repo <path>] [--id <ULID>] [--key-id <opaque-id>]
    [--operation-id <ULID>] [--request-id <ULID>]
    [--input <file|->] [--prepare | --confirm <confirmation-id>]
```

`--help` and `--version` exit zero without starting services. Global options
are accepted before or after the subcommand. Unknown commands/options are usage
errors. Repository-scoped commands require `--repo`; there is no implicit
"most recently selected" repository. Paths resolve relative to the invocation
directory, then normalize through the domain service. For reads, a linked
worktree maps to its repository's common Git identity, while item operations still resolve
their one canonical context. File paths inside input objects are documented
as repository-relative or invocation-relative by their command.

Amended 2026-10-20 by C2: ordinary mutation root resolution refuses a linked
worktree's root with `not_repository_root`; C3's approved `index rebuild`
exception is documented under [Index maintenance](#index-maintenance).
Mutation roots are joined to the invocation directory,
not canonicalized by the CLI: create can name an absent root, and remove can
name the exact stored root of a missing registration directory.

All item/comment identifiers are full canonical ULIDs. Titles and display
abbreviations are never mutation selectors. Nonconforming resources without a
valid ID are inspected/repaired by exact path plus observation token. Short IDs
remain separate research; no lossy alias is introduced by this RFC.

Amended 2026-10-18 by C1: reads take their inputs as flags; `--input`,
`--request-id`, `--prepare` and `--confirm` are mutation-only and are refused
by C1 reads. `--non-interactive` is accepted but has no effect in C1.

Mutation `--input` contains one UTF-8 JSON object, including Markdown bodies as strings.
`-` consumes stdin once. Mutations do not accept bodies/passphrases in command
arguments and do not launch an implicit `$EDITOR`. A caller can edit files
with its own tools, then submit them. Unknown input fields and invalid enum
values are rejected to catch mistakes. Missing and explicit `null` differ:
missing optional update fields leave values unchanged; `null` clears only a
documented nullable field. Empty strings do not mean clear.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): inside the optional `metadata` object of an input (see [Input objects are closed](#c2-mutation-options-and-input-schemas)), `null` removes a key; it is the one place where `null` clears something that is not a documented nullable field. `metadata` itself is never `null`: `"metadata": null`, or a value that is not an object, is `invalid_input`. `{}` is the same as leaving `metadata` out.

Amended 2026-10-18 by C1: `MANYHANDS_DATA_DIR` is an advanced/testing override
for the application data directory. Unset uses the platform default; a nonempty
absolute path is used directly, and a relative path resolves against the
invocation directory. An empty value is `invalid_path`, exit 2. Opening services
may create/migrate this directory; help, version, usage errors and unavailable
commands do not open it or initialize the Git transport.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; design R-11 and D-1): `MANYHANDS_FACTORY_DIR` is the second override of this kind, for the factory directory, where the definition approvals live in `store.sqlite3` (mode 0600, created inside an existing directory by the first approval and never truncated) and the factory's own data directory, `data/`, which `factory approve` reads in place of `MANYHANDS_DATA_DIR`. Like `MANYHANDS_DATA_DIR` it is read by the CLI alone, which hands the library the directory; the library never reads the environment. It resolves as `MANYHANDS_DATA_DIR` does: unset uses `manyhands-factory` under the platform's local data directory (`~/.local/share/manyhands-factory` on Linux), a nonempty absolute path is used directly, a relative path resolves against the invocation directory, and an empty value is `invalid_path`, exit 2, from every verb that opens the service (not help, version or a usage error). Nothing in this Cycle creates the directory: a definition write records its approval only where the directory exists (otherwise the answer's `approval` is `not_applicable`), and `factory approve` creates nothing in a directory that holds no `data/manyhands.sqlite3`, while an approval with `--digest` creates only the store's file (with SQLite's own side files) inside the directory it finds; where the factory's registry exists, `factory approve` opens it as every read opens its data directory, migrating it.

## Command taxonomy

`--repo` is required except for `repo list`, `key` commands, `host list`, `host inspect`,
`request show`, `request cancel`, `id new` and help/version operations.
Amended 2026-10-20 by C2: the request verbs refuse `--repo` and select the
application-level record with required `--request-id`. `--id` selects an item,
`--key-id` selects a key, and `--operation-id` selects an operation; their names
are not interchangeable. Every verb has human and JSON output. Each row lists command-specific inputs;
IDs, request IDs, observation and consent rules below apply where relevant.

Amended 2026-10-18 by C1: `host inspect --authority <host[:port]>` reads
application-global pins and refuses `--repo`; bracketed IPv6 is accepted and
the port defaults to 22. `folder list` joins the reads. `document show` and
`ticket show` require exactly one of `--id` or repository-relative `--path`;
only `--path` accepts an optional `--context` worktree path. `path observe`
and `ticket check` move to C3. F2's `request show`, `request cancel` and
`host observe` join C2, and `operation abandon` joins C4.
Amended 2026-10-20 by C2: all eighteen C2 verbs are available with the rules
below. Amended 2026-10-24 by C3: all thirteen C3 verbs are available, and
C4's and C5's were then cataloged as planned until their Cycles delivered
them. Amended 2026-10-30 by C4 (R-1; decision 7): all eight C4 verbs are
available, the new `item republish` among them. Amended 2026-11-03 by C5
(decision 3; R-8): all ten C5 verbs are available: the six planned ones
(`document promote`, `ticket close` and the four `poll` mutations) and the
four `context` verbs. No verb is cataloged as planned; see
[Exit statuses](#exit-statuses-and-partial-completion) for
`command_unavailable`.

Amended 2026-11-06 by the [completed-context retirement follow-up](../Cycles/wave-03-completed-context-retirement.md)
(D1–D14 approved 2026-11-04; D15, 2026-11-06): `context retire` and the
explicit `poll once --retire-completed` option are delivered on that ticket
branch. The catalog has **78 verbs, 42 mutating**, with **24 input-taking**
verbs. Both existing CLI exemptions, library `context prepare` and `context
release`, remain exempt; retirement adds no input schema or exemption. The
[retirement contract](#completed-context-retirement) below records actual
interfaces and recovery, not whole-feature/final-gate approval.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-1): the catalog has **95 verbs, 52 mutating**, with **28 input-taking** verbs (`tests/cli/inventory.rs` counts all three). Ten of the 95 are new in this Cycle: four mutating and input-taking (`agent add`, `agent save`, `queue add`, `queue save`) and six reads (`agent list`, `agent show`, `agent check`, `queue list`, `queue show` and `factory approve`, which is catalogued as a read as `request cancel` is). The two CLI exemptions, library `context prepare` and `context release`, remain exempt, and the Cycle adds none.

Amended 2026-12-08 by Wave 07 Cycle 06 (vh-eqzn3; the Cycle's design D-2): the catalog has **99 verbs, 52 mutating**, with **28 input-taking** verbs, in place of the counts above (`tests/cli/inventory.rs` counts all three). Four verbs are new in this Cycle, `factory setup`, `factory run`, `factory stop` and `factory status`, and none is mutating or takes input: `factory setup` and `factory run` are catalogued as unlocking reads, as `host observe` is, and `factory stop` and `factory status` as reads, each catalogued as delivered by `C5`, as Cycle 04's verbs are. The counts were taken from the catalog: the help golden `tests/fixtures/cli_v1/help_root.json` lists 99 verbs, 52 of which carry the `--prepare` option that marks a mutating verb (the inventory test's own test, which also holds them to the mutation boundary's bound commands; `src/bin/manyhands-cli/catalog.rs` declares 52 `Kind::Mutation` entries) and 28 of which carry `--input`.

Amended 2026-12-10 by Wave 07 Cycle 06c (vh-0z35y; K-10 and the design's Part H): with this Cycle alone the catalog has **100 verbs, 52 mutating**, with **28 input-taking** verbs, in place of the counts above; with Cycle 07's `factory check` (the paragraph below) the merged catalog has **101 verbs, 52 mutating**, with **28 input-taking** verbs. One verb is new, `factory clear`, catalogued as a read that is not mutating and takes no input, as `factory stop` is, and delivered by `C5`. The help golden `tests/fixtures/cli_v1/help_root.json` lists 101 verbs, 52 of which carry `--prepare` and 28 `--input`.

Amended 2026-12-10 by Wave 07 Cycle 07 (vh-pwd36; the Cycle's design D-5): with this Cycle alone the catalog has **100 verbs, 52 mutating**, with **28 input-taking** verbs, in place of the counts above; with Cycle 06c's `factory clear` (the paragraph above) the merged catalog has **101 verbs, 52 mutating**, with **28 input-taking** verbs (`tests/cli/inventory.rs` counts all three). One verb is new in this Cycle, `factory check`, which is not mutating and takes no input: it is catalogued as a read, delivered by `C5` as the factory's other verbs are; the help golden `tests/fixtures/cli_v1/help_root.json` lists 101 verbs, 52 of which carry the `--prepare` option and 28 of which carry `--input`.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-11 and the design's Part H): `factory login` is new, catalogued as an unlocking read that takes no input and is not mutating, and delivered by `C5`; with it the catalog has **102 verbs, 52 mutating**, with **28 input-taking** verbs (`tests/cli/inventory.rs` counts all three), and the help golden `tests/fixtures/cli_v1/help_root.json` lists 102 verbs. The Cycle's second verb, `factory follow`, is new too, catalogued as a read that takes no input and is not mutating, and delivered by `C5`: with it the catalog has **103 verbs, 52 mutating**, with **28 input-taking** verbs, the help golden lists 103 verbs, and the data roots are 96.

Amended 2026-12-14 by ticket vh-xmza1 (`01M73V4F416W347GPCNAYRTXB0`): an additive v1 field. Every stored operation (`operation list`, `operation show`, and the operations of `repo inspect` and `index status`) carries `owes_only_index_hand_off`, a boolean. It is true for a pending local operation whose own work is recorded as done and that has handed off to indexing, so that all it owes is its index hand-off and `operation resume` finishes it without the original request; it is false for every other operation, including every remote and key-material one. It is the library's own judgment (`LocalRow::owes_only_its_hand_off`), so a front end reads it instead of deriving it from `state` and `completed_step`. `schemas/v1/operation.schema.json` lists it.

Amended 2026-10-24 by C3: the C3 taxonomy rows below specify selectors and
input fields. Every C3 verb requires `--repo`; only the four ID-selected
mutations declare `--id`. No C3 mutation accepts `--context`. Input fields
are JSON strings unless a different type is stated; bodies and repair sources
have no argv, environment or secondary-file input channel.

Amended 2026-10-30 by C4 (R-2 and R-32; the C4 design's Grammar And
Per-Verb Rules): the C4 rows below (`comment add`, `item sync`,
`repo sync`, `item republish`, `conflict show`, `conflict resolve`,
`operation resume` and `operation abandon`) specify selectors and input.
Every C4 verb requires `--repo`. `comment add`, `item sync` and
`item republish` take `--id`, whose kind one `show_item` read resolves;
the conflict and operation verbs take `--operation-id`. Only `comment add`
and `conflict resolve` take `--input`; the other C4 mutations refuse it as
a usage error. No C4 verb accepts `--context`.

Amended 2026-11-03 by C5 (decision 3; R-2, R-8 and R-15; the C5 design's
Local-Sync Verbs): the four `context` rows below are new, and select and
take input as [C5 completion options and input schemas](#c5-completion-options-and-input-schemas)
says. Every C5 verb requires `--repo`. `document promote`, `ticket close`
and the two local reads take `--id` or `--operation-id`; only
`poll configure`, `context sync-local` and `context resolve-local` take
`--input`. No C5 verb accepts `--context`. The library's `context prepare`
and `context release` are the desktop's and stay out of the CLI catalog
(owner question 5).

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-1): ten verbs join the catalog, each catalogued as delivered by `C5` although none is among C5's own, so the tag no longer names a Cycle (the `context cleanup` precedent): `agent add`, `agent save`, `queue add` and `queue save`, the definition writes, `agent list`, `agent show` and `agent check`, the definition reads of one repository, `queue list` and `queue show`, the queue reads of every repository, and `factory approve`. Their rows follow `context cleanup`'s, and [Definition writes](#definition-writes) and [Definition reads and `factory approve`](#definition-reads-and-factory-approve) below say what they do. Two sentences of the C5 paragraph above no longer hold as written. "Every C5 verb requires `--repo`" is true of seven of the ten, which take it as the other C5 verbs do, and of every other C5 verb; `queue list`, `queue show` and `factory approve` refuse `--repo` (a `usage_error`, exit 2), since the first two read every repository registered in the data directory in use and the third reads the factory directory's own registrations, so the rule at the head of this section (`--repo` is required except for `repo list`, the `key` commands, ...) gains those three. And "only `poll configure`, `context sync-local` and `context resolve-local` take `--input`" is now "only those three and the four definition writes": `agent add`, `agent save`, `queue add` and `queue save` take `--input` (required, one closed object each, with its schema and example under `schemas/input/v1/` and `tests/fixtures/cli_input_v1/`), `--request-id`, `--prepare` and `--confirm`, and answer the last two with `not_confirmable`, exit 2; the six reads take none of `--input`, `--request-id`, `--prepare` and `--confirm`. No one of the ten accepts `--context`.

| Commands | Inputs and behavior |
| --- | --- |
| `repo list` | Registered repositories and their latest discovery/recovery state; no network. Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): each repository's `configuration` object carries the two fields described at `repo inspect`, read from the index. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): each repository's `setup` is null or its pending setup `{ id, kind, state, request_id, branch, remote, integration, pull_request }` (`schemas/v1/repository_setup.schema.json`, nullable). `kind` is `enable` for a first-time setup and `change` for a change of an enabled repository's setting. `state` is `recorded` until the remote holds the setup's branch, then `published`. `branch` is `manyhands/setup/<id>`, `remote` the setup remote's name, `integration` the intended mode, and `pull_request` the link `{ source, target, forge, url }` (`schemas/v1/pull_request.schema.json`), whose `url` is null when the forge needs the remote's URL, which this index-only read does not read. A setup that the local primary already holds reads as none, from the index's configuration blob, so a complete setup can show until the next refresh. A record that cannot be read gives `setup` null and the problem `setup_unreadable` in `configuration.problems`, as `operations_unreadable` does for `operations`; `repo remove` clears it. Human output adds ` setup=<state>` to the repository's line. Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): each repository's `publication` is `"on"` or `"off"` (`schemas/v1/repository_summary.schema.json`, required). It is the registry's `repositories.publication`, which no commit ever holds; a registration made before this Cycle reads `on`. Human output adds ` publication=off` to the repository's line only when it is off, so ordinary human output is unchanged. |
| `repo inspect` | Selected path, configuration, primary, identity and observed problems. Does not enable it. Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): the `configuration` object gains `integration` and `forge`, and its schema (`schemas/v1/repository_configuration.schema.json`) requires both. `integration` is `"direct"` or `"pull_request"` when `state` is `valid` and null otherwise; a configuration without the key is direct. `forge` is `{ "kind", "web_url", "pull_request_url" }`, each a string or null, when the valid configuration has a `[forge]` table, and null otherwise. It is the configured setting, not a forge recognised from the remote. Human output adds `Integration: <mode>` for a valid configuration and, when there is a forge, `Forge: <kind>` (or `Forge: <pull_request_url>` for a setting with only a template). The index RFC and the canonical schema RFC describe the keys. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): `setup` is as at `repo list`, with the full link: its `url` is built from the setup remote's fetch URL in Git's configuration and the configuration's `[forge]`, and is null when no forge is recognised and no template is set. `repo inspect` reads the local primary, so a setup it already holds reads as none. A setup record that cannot be read gives `setup` null and the problem `setup_unreadable`. Human output adds `Setup: recorded, not published yet` or `Setup: waiting for <branch> to merge into <primary>`, then the link's line: `pull request: <url>`, or `open a pull request from <branch> into <primary>` when there is no URL. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): two read-only problem codes join `configuration.problems` (`problem.schema.json` and `index_problem.schema.json`), each with a null path: `primary_not_checked_out`, "The root checkout is not on the primary branch, so polls do not bring merges in, and a setup does not activate, until it is: check out the primary branch.", and `primary_dirty`, "The root checkout has changes or an operation in progress, so polls do not bring merges in, and a setup does not activate, until it is clean: commit, move or remove them." They are read for a registered repository whose registry records a publication remote (the polling state's known remote, which a poll keeps when the working tree's configuration cannot be read) or which has a pending setup, and for no other: a repository with neither is not warned. The primary is the registry's known one, or the pending setup's record when the registry knows none, never the working tree's `.manyhands/config.toml`, which a root on another branch may lack. The reading is the poll's own guard for the primary (`root_checkout`, so that what is reported and what a poll does cannot differ): a HEAD that is not on the primary (another branch, a detached HEAD, a primary that another worktree holds or that does not exist) is `primary_not_checked_out`, and changes, untracked files, an index that does not describe HEAD, or a merge, rebase or other operation in progress is `primary_dirty`. Human output prints them as other problems. Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): the inspection gains `publication` (`schemas/v1/repository_inspection.schema.json`, required): `"on"` or `"off"` for a registered root and null for an unregistered one. Human output adds `Publication: off` only for an off registration. The setting is registry-only: an `index rebuild` of a removed root registers it `on` again, so check `repo inspect` after rebuilding a local-only registration. Amended 2026-12-14 by vh-5qq1g: `pull_requests` lists the items whose pull request link this clone gave and which is still outstanding, each `{ id, kind, slug, pull_request }` with `pull_request` as `ticket show` gives it (`schemas/v1/repository_inspection.schema.json`, required), by the same rule: a closing ticket, a withdrawn ticket whose row is kept, and a document the primary does not hold; no closed ticket and no document the primary holds. Ordered by kind (`document`, then `ticket`) and ID; empty for a repository that is not registered. When it cannot be read it is empty and `configuration.problems` holds `pull_requests_unreadable`. Human output adds one `Pull request: <kind> <id> <slug>: <link>` line for each. |
| `repo create`, `repo enable` | Input `primary_branch`, optional `identity: {name, email}` and `ticket_slug_prefix`. Supplied identity is included in the explicit confirmation preview and persisted only in repository-local config. Create requires an unused/empty target. Missing effective identity returns recovery before the initialization commit; never invent or write a global identity. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): `repo enable` (not `repo create`, which refuses them as unknown fields) takes three more optional input fields: `publication_remote` (a remote's name), `integration` (`direct` or `pull_request`) and `forge` (an object of optional strings `kind`, `web_url` and `pull_request_url`). For a repository with no configuration the mode is `integration` when given; otherwise, when `publication_remote` is given, the default that Cycle 01's recognition gives for the remote's fetch URL and `forge` (`pull_request` for a recognised forge, else `direct`); otherwise direct. A pull-request configuration with no remote, or with an invalid forge, is `invalid_input` before anything is written, and a named remote that is missing or not SSH is `invalid_remote`. A direct enable with `publication_remote` or `forge` writes them in its "Initialize Manyhands" commit, and one without them is unchanged. A repository that already has a valid configuration (a clone) registers as before, and a supplied field that differs from the configuration is `invalid_input` with nothing written. **A pull-request enable never commits to or pushes the primary.** It checks the branch, the worktree and the identity as before (an unborn HEAD is `wrong_branch`), then registers the repository as setup pending, with no configuration, and records the setup (its intended configuration, remote and primary, and a digest of the remote's endpoints, never a URL, credential or identity), writes the supplied identity and the worktree exclusion, and publishes: it fetches the remote's primary, commits the configuration on it as "Set up Manyhands", and pushes that commit to the branch `manyhands/setup/<id>`, alone. Its preview is `setup_preview` (effects `worktree_exclusion_written`, `repository_registered`, `setup_recorded`, `setup_branch_committed` and `setup_branch_published`; the observation also binds the mode, the forge and the remote's fetch and push URLs), and contacts no remote. Its answer is `ok`, exit 0, with `publication` `published` and data `setup` (`setup_mutation`: `{ type: "setup", id, kind, state, request_id, branch, remote, integration, pull_request }`, `state` `published`), and no `commit_oid`: the setup commit is never on the local primary. Three refusals at the fetch end the setup, finally: the record and a first-time setup's registration are removed and the request is finished with the refusal in one transaction, so the same request, sent again, replays it. They are `remote_primary_missing`, `remote_already_set_up` (the remote's primary already holds a configuration: update the checkout and enable again, which registers it as a clone) and `primary_has_local_commits` (the local primary has commits the remote's lacks, with the data `primary_local_commits` of `repo sync`). Every other stop after the setup is recorded keeps the record and leaves the request accepted: it answers `partial`, exit 4, with that code and the `setup` data (`state` `recorded`), and the same request, sent again with the same confirmation, continues from the record, makes no second registration, record or branch, and pushes once. Those codes are `no_selected_key`, `key_unavailable`, `key_rejected`, `unlock_required`, `unlock_failed`, `host_approval_required` (its recovery is `host.approve`, or `host.replace` for a changed key, and `host observe` and `host approve` read the setup's remote), `transport_unavailable`, `remote_unavailable`, `busy`, `identity_required`, `recovery_required` (the remote's setup branch is at another commit, or the remote's URL changed since the setup was recorded) and `internal_error`. Two enables of one root at the same time answer `busy` to the second, and `setup_pending` on its retry. Until the setup merges the repository is registered with no configuration: `repo inspect` shows `setup`, the gated verbs answer `setup_pending` ([the pending setup gate](#pending-setup-gate)), and `poll once` finishes it. `request cancel` asks nothing of a setup request, and Ctrl-C ends the process with the request accepted; `repo setup-cancel` or `repo remove` ends the setup. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): a pull-request setup's activation, by `poll once`, fast-forwards the local primary and records `merged_at` as every Manyhands move of it does (see `poll once`). Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): `repo enable` (not `repo create`, which refuses it as an unknown flag) takes the flag `--local-only`, with no value. It registers the repository with **publication off**: the registry's `repositories.publication` is `off`, which no commit ever holds, and every write stays local and leaves nothing pending. For a clone that already has a valid configuration it skips the remote eligibility checks (`invalid_remote` is not answered for a remote the clone lacks or that is not SSH), so a worker's clone whose configuration names `origin` can be enabled with it; the same enable without the flag still answers `invalid_remote`. For a repository with no configuration every remote check stays, since that enable commits the configuration every clone reads, and its "Initialize Manyhands" commit is written as a direct enable writes it, with no publication key. It never sets up pull-request mode: an intended `integration` of `pull_request`, explicit or by the forge's default, is `invalid_input` with nothing written. On a registered root the stored setting is compared first, whatever the state of its configuration: the other setting, with or without the flag, is `invalid_input` before any other check, so the way to change the setting is `repo remove` and `repo enable` again; the same setting goes on to the usual checks (`already_applied` for a registration that is as requested). The preview's details hold `publication`: `"off"` when the flag is set and `null` otherwise (`preview.schema.json`; owner decision 12 of 2026-12-05, which follows the closed-schema rule); human output adds `Publication: off` only when it is off. The flag joins the request's digest only when set, so every earlier request replays. Publication off is not a trust boundary: it keeps this tool from reaching the remote and says nothing about what Git or another tool can do with the clone. Let running work finish before changing the setting (see [the publication gate](#publication-gate)). |
| `repo remove` | Remove registration only; preserve repository and drafts. Confirmation required. An unavailable repository can be selected by its exact stored root; unrelated unfinished work remains blocked. Amended 2026-11-25 by Wave 06 Cycle 02 (decision 16): a pending setup never blocks it. It drops the setup's record with the registration, finishes every accepted `repo enable` or `remote select` request that the record names or whose operation recorded the setup as `cancelled` (and an accepted `repo setup-cancel` request as `already_applied`) in its removal transaction, with the root present or gone, and leaves both setup branches, the local one and the remote's. The same request, sent again, answers its stored `cancelled` envelope and records no second setup. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): a setup record that cannot be read (`setup_unreadable`) is cleared with the registration too. |
| `repo setup-cancel` | Added 2026-11-25 by Wave 06 Cycle 02 (design Part H; `delivered_by` C5). Takes `--repo` only and refuses `--input`. Confirmed: its preview (`setup_cancel_preview`) reads the registry alone and names the setup, its kind, state, branch and remote, and the effects `setup_branch_deleted_remotely` (when the setup has a commit), `setup_branch_deleted`, `setup_record_removed` and, for a first-time setup, `repository_unregistered`. A repository with no setup is a no-op (`already_applied`). The confirm, under the setup lock: fetches the remote's primary once; when the primary already holds the setup it is `recovery_required` and nothing changes (run `poll once`, which finishes a merged setup); deletes the remote setup branch only while it is at the recorded commit (kept, and said so, at any other commit; a delete the server refused or lost is `push_rejected`, retryable), and observes the result on a connection of its own; deletes the local setup branch at the recorded commit and the private base ref; then in one transaction ends the record, for a first-time setup unregisters the repository as `repo remove` does, and finishes the setup's own request as `cancelled` and its own with its answer (`setup_cancel` data: `setup_id`, `kind`, `remote_branch`, `local_branch`, `unregistered`). A setup that was never pushed needs no connection. After the cancel recorded its own row, a key, unlock, host or network stop, `busy`, or another operation in the way that appears later changes nothing more and leaves the request accepted: the same request goes on. Before the row is recorded (the setup lock's `busy`, or another operation in the way at the begin) the request record is deleted, nothing was sent, and a new request starts afresh. The `recovery_required` of a merged setup names the setup in its `setup` data, which tells it from the other `recovery_required` answers. A local setup branch that HEAD names is kept (`local_branch` `kept`), as one at another commit is. A repository that is not registered, or has no setup, is `already_applied`. Not gated by a pending setup. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): its local operation's action is `cancel_setup`, so `operation list`, `operation show` and `operation abandon` name it; `request cancel` asks nothing of it; and the `recovery_required` of a merged setup offers `repo.inspect`, while its human output says to run `poll once`. |
| `repo identity` | Inspect effective name/email and source. |
| `repo identity-set` | Input `name`, `email`, optional nullable `initials`; missing leaves initials unchanged, null clears, a string sets. Explicitly writes repository-local Git config, never global config. Confirmation required. |
| `remote list` | Names, redacted locations and publication selection; never echo embedded credentials. |
| `remote add` | Input `name`, `url`; add the named configuration, without implicit publication selection. |
| `remote remove` | Input `name`; preview tracking-reference/upstream effects and require confirmation. The publication remote is refused with `publication_remote_in_use`, so preview `publication_affected` is always false. |
| `remote select` | Input `name` (SSH only) or `null` to clear publication selection. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): the input also takes optional `integration` (`direct` or `pull_request`) and `forge` (an object as at `repo enable`, or null to remove the `[forge]` table; absent leaves it). The intended configuration is the primary's, with `publication_remote` set to `name` and `integration` and `forge` replaced when given, and clearing the remote of a pull-request configuration is `invalid_configuration`, before any other check. A configuration equal to the current one is `already_applied` with nothing written. A direct repository that stays direct keeps today's commit on the primary, with a forge change in the same commit, and answers `external_change` when the primary turned pull-request mode while the request waited for the lease. A direct repository that turns pull-request mode, naming any SSH remote (a first or a different one), and a pull-request repository that keeps its remote, in either mode, go through a setup branch; a pull-request repository naming another remote is `invalid_input` (the skills give the route by hand). The setup-branch path is the pull-request enable's, for a setup of kind `change`: the record holds the primary's current configuration as its start, the commit is "Change Manyhands setup" on the setup remote's primary, the answer is `ok` with data `setup`, and the primary's configuration, the local primary and HEAD do not change. Its refusals are the enable's but `remote_already_set_up`; a base whose configuration is no longer the starting one answers `external_change` (for the same remote a `poll once` comes first; for another remote, that remote's primary must hold this repository's current configuration), and a close or promotion that is unfinished or accepted, or another accepted `remote select` (a request still in flight, not this one), answers `recovery_required` naming it and starts no setup. Its stops are the enable's, owed. While a change is pending every write but the verbs refused for any setup carries on in the current mode and on the current remote. A change on the same remote completes when the local primary holds a different configuration, by a `poll once` that fast-forwards it or by a pull, and `poll once` does not say so (`repo inspect` shows `setup` null); a change on another remote is activated by `poll once` as a first-time setup is. The verb stays unconfirmed, and a selection with neither new field is unchanged. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): a setup's activation by `poll once` records `merged_at` the same way, and reports none. |
| `remote history`, `remote resolve-history` | Amended 2026-11-07 by vh-hyksw (the remote history repair). `remote history` is an unjournaled read of kind unlocking read, like `host observe`: it takes `--repo` only and refuses `--input`, `--request-id`, `--prepare` and `--confirm`, and it allocates a fresh operation and request ID for every call, so a replayed terminal poll never hides a fetch. It runs one reserved, complete poll of the publication remote, with the unlock prompt at a terminal. That poll has the side effects of `poll once`: it may fast-forward a clean context and materialize one, and it never pushes. Only Ctrl-C cancels it (`request cancel` does not reach it). It then lists every context whose publication history is unknown, or that its poll just resolved, with `item_id`, `kind`, `branch`, `local_oid`, `remote_oid`, the relation of the two, the poll's `disposition`, `resolved`, and the `choices` on offer (`publish`, `release`), and `cache_loss`, the repository-wide lost-history flag. The poll's stops answer as `poll once` answers them, arm for arm. In human output a context's choices read `publish (release: desktop only)`, because a release of the context is the desktop's. `remote resolve-history` is confirmed: it clears the repository-wide lost-history flag, and then deletes the marker file, once no context reads unknown; while one does, it is `recovery_required`. |
| `key list`, `key show` | Non-secret registrations, selection, ownership and fingerprint; show takes an opaque key ID. |
| `key generate` | Input `label`, `protection` (`passphrase` or `none`); passphrase comes only from masked terminal interaction. |
| `key import` | Input `label`, invocation-relative `private_key_path`, optional `public_key_path`; register by reference. |
| `key select`, `key clear` | Explicit shared selection or clearing; never changes Git commit identity. |
| `key remove`, `key delete` | Unregister only, or separately delete owned generated files. Delete requires exact effect confirmation and cleared selection. Imported deletion is rejected. |
| `key public` | Return public-key text/fingerprint if available; never private contents. |
| `host list`, `host inspect` | Non-secret application-global pins; inspect takes `--authority`, never `--repo`. No network observation. |
| `host observe` | Required `--repo`, optional `--authority <host[:port]>` (bracketed IPv6, default port 22); observes configured SSH authorities without writing a pin. May unlock for authentication. Human output supplies the next approve/replace input object. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): without `--authority` it takes the configuration's publication remote when there is one and the pending setup's remote otherwise, and with `--authority` the matching authority of either. It works on a setup-pending repository that has no configuration, reading the setup's remote from its record, and stops where publishing would (`no_selected_key`, `unlock_required`). |
| `host approve`, `host replace` | Input exact `authority`, `algorithm`, `fingerprint`; replacement also requires `old_fingerprint`. Explicit confirmation, transport re-observation and authentication with the selected key are required before storing trust. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): the same choice of remote: an approval for the setup's remote verifies and authenticates through the setup's transport, and a repository with a pending setup is not gated for them. |
| `document list`, `document show` | Tree/list or complete item DTO, including source, metadata, observation and context. Show takes `--id` or `--path` with optional `--context`. Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): a document read from its active context gives the item's `pull_request` (the link record's link), in either mode, when this clone has a link row for it and the primary does not hold the document. It is null once the primary holds the document, for a document with no row or no active context, and in every list. Show's check is the cheaper twin of the content proof that promote uses: it reads the trees' entries and loads no blob, and it holds the document when a primary the pull-request rules may use (the tracking primary, or the local primary when that is the tracking primary or behind it) has a regular file at the document's path in the branch's tip and the proof's entry comparison finds nothing of the tip unheld, and the remote's copy of the branch is absent, equal to the tip or behind it. It can differ from the full proof only in a repository with missing objects, a document ID held at two paths, a primary copy that does not parse, or a document moved on the primary, and it is as fresh as the last fetch. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): the item gains a top-level `merged_at` (required, nullable, in `item.schema.json`): when the primary's current copy of the document arrived, in `closed_at`'s format (RFC 3339, UTC, whole seconds), as this clone recorded it (`poll once` says how). A complete read (`show`, and `show --path`) fills it for a document this clone has a record for, from its primary copy or its active context alike, and for an edit in progress it is the time of the version the primary holds. It is null for a nonconforming entry, for a document this clone saw no arrival of, and in every list. Human `document show` prints `Merged at: <time>` after the title when it is set. A clone saw no arrival when it was cloned after the merge, when its process was lost between the move and the record or its resume skipped the move, when its registry was replaced as corrupt, when it was removed with `repo remove` and enabled again, or when the primary was moved outside Manyhands (a person's own `git pull` or `git merge` at the root, or `conflict resolve`). Amended 2026-12-04 by vh-4wqvr (front-matter metadata): `document list` takes `--metadata key[=value]` (repeatable; every one must match), described under List ordering below. Human `document show` prints one `Metadata: <key> = <json>` line for each project-defined front-matter key, after the `Team:` line. |
| `folder list` | List indexed document folders under `docs/`; no scan or refresh. |
| `folder create` | Required `--input` with repository-relative `path` under `docs/`; primary-only local empty folder until content is added. |
| `document create` | Required `--input` with `item_id` (canonical ULID), repository-relative `path`, `title`, `body`. Explicit IDs support safe automation retries; no `--id`. Amended 2026-12-04 by vh-4wqvr (front-matter metadata): optional `metadata`, an object of project-defined front-matter keys to set; a `null` member is refused in a create. |
| `document save` | Required `--id`, `--input` with `observation`, optional `title`, optional `body`; omitted draft fields are filled once. Preserve unknown metadata; no implicit publication. Amended 2026-12-04 by vh-4wqvr (front-matter metadata): optional `metadata`, a patch over the document's project-defined keys: a key sent is set, `null` removes it, a key left out stays. It is never filled from a read. |
| `document move` | Required `--id`, `--input` with source `observation`, repository-relative `destination_path`, `destination_observation` from the document's context (primary if none); preserve ID and checkpoint both paths. |
| `document repair`, `ticket repair` | Required `--input` with exact repository-relative `path`, `observation`, corrected complete `source`; no `--id`. Preview and explicit confirmation, including ID adoption. Validate identity/schema and use an owned authoring context, never patch primary as a shortcut. |
| `ticket list`, `ticket show` | Canonical metadata/body, context, conformity and observation. List includes closed tickets unless filtered. Show takes `--id` or `--path` with optional `--context`. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): the closure object gains `merged_at` (required, nullable, in `item.schema.json`): when the primary's copy of the closure arrived, in `closed_at`'s format, as this clone recorded it. A complete read (`show`, and `show --path`) fills it for a ticket whose closure state is `closed` and for which this clone has a record, and it is null in every other state, for a closure this clone saw no arrival of (the reasons at `document show` hold) and in every list. It is the committer time of the newest first-parent commit of the range the primary moved over that changed the ticket's file: for a merge commit or a squash that is the merge or squash commit, and for a fast-forward, which Git records no time for, the newest branch commit that changed the file (the closure commit, or a later save on its branch). Human `ticket show` prints `Merged at: <time>` after the closure lines when it is set. A closed ticket's `pull_request` is null whether or not this clone's link row remains, which amends Cycle 03's rule that `ticket show` gives the link while the clone has its row: the link ends when the primary holds the closure, as it does for a document, and it is given as before while the ticket reads `closing` or `open`. Retirement still deletes the row. Lists give no `merged_at` and no link. Amended 2026-12-04 by vh-4wqvr (front-matter metadata): `ticket list` takes `--metadata key[=value]` (repeatable; every one must match), described under List ordering below. Human `ticket show` prints one `Metadata: <key> = <json>` line for each project-defined front-matter key, after the `Team:` line. Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): every ticket item carries the five top-level keys `queue`, `priority` (an integer), `assignee`, `worker` and `worker_since` (in `closed_at`'s output format), each null when absent, and always null for a document and for a nonconforming entry; `item.schema.json` requires them and allows null, as it does every item field. A list gives them from the index and `ticket show` from the ticket's file. A ticket's `problems` can hold `invalid_queue`, `invalid_priority`, `invalid_assignee` and `invalid_worker`, after its stored relationship problems and before the computed ones, in a list and in `show` alike. `ticket list` takes the field filters and `--order`, described under List ordering below. Human `ticket show` prints `Queue:`, `Priority:` and `Assignee:` after the `Team:` line, with `-` when absent, then `Worker:` and `Worker since:` when the ticket has a worker record, then the `Metadata:` lines; human `document show` prints none of them. Amended 2026-12-15 by vh-8t0q1: a complete read of a ticket gives the problem `retire_pending` (path: the ticket's file) when the primary's copy holds a closure and the copy read is the ticket's still-active context, whose status and comments are then out of date: the factory closed the ticket and this clone has not retired it. It is in `problems` of `ticket show` and `ticket show --path`, human output prints it as any other `Problem:` line, and it is in no list and no other state (a closing ticket, a ticket read from the primary's copy, a document). Its guidance: run `poll once --retire-completed` or `context retire --kind ticket`. It is a read-only code (`problem.schema.json`, `index_problem.schema.json`), never stored. `comment list` gains the same `problems` array (`comment_list.schema.json`, required), with the same rule for the item whose comments are listed and empty otherwise; human `comment list` prints its `Problem:` line before the index note. Amended 2026-12-27 by vh-s6y31: for an item whose own worktree is not a valid context, `data.problems` also holds its `context_problem` and `complete` is false, since the comments on its branch cannot be read; an item only its branch holds answers `items: []` with `data.context` of kind `invalid`, instead of `item_not_found`. Nothing else about the reads, and no retirement, changes. Amended 2026-12-27 by vh-s6y31: an item whose own worktree is not a valid context is a present item that needs repair, never `item_not_found`. `ticket show` and `document show` of it, and `ticket list` and `document list`, carry a `context_problem` at `.manyhands/worktrees/<ULID>` whose guidance is fixed per reason (`unreadable`, `not_registered`, `misplaced`, `wrong_branch`, `item_missing`, and `operation_pending` while an unfinished Manyhands operation holds the item), with the problems behind a missing item (`duplicate_id`, the item file's own) at paths inside that folder. When the primary holds the item, that is its copy with the problem added. When only its branch does, the answer is `ok` with an entry of `context.kind` `invalid`, `path` `.manyhands/worktrees/<ULID>` and every field but `id` and `kind` null, listed under every filter as a nonconforming entry is; `queue show` leaves it out. A directory no authoring branch names has no entry, and `index status` still reports it. `show --context <that worktree>` keeps answering `invalid_path`. Human `show` prints a `Guidance:` line under a `context_problem`; a list prints the entry as `<ID>  needs repair  <path>  <codes>`. Every write keeps its answer for such an item (`item_not_found`). |
| `path observe` | Required `--path` (repository-relative), optional `--context` (invocation-relative worktree path, defaults to root). Read the path's observation, including an absent-path token; no mutation options. |
| `ticket check` | Required `--id` and at least one of `--deps <ULID,...>` or `--parent <ULID>`. Read-only complete relationship proposal; rejection is data in `ok`, exit 0. |
| `ticket create` | Required `--input` with `item_id` (canonical ULID), `title`, `type`, `status`; optional `project`, `team`, `body` (defaults empty), `initials`, `deps` (string array or null), `parent` (string or null). No `--id`. Closure metadata and `slug` cannot be supplied; free-form status `closed` does not lifecycle-close the ticket. Amended 2026-12-04 by vh-4wqvr (front-matter metadata): optional `metadata`, an object of project-defined front-matter keys to set; a `null` member is refused in a create. Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): optional `queue` (a string), `priority` (an integer) and `assignee` (a string), set as given; `null` is refused in a create, as for `project`. A value outside the forms of the [canonical content schema](canonical-content-and-comment-schema.md#tickets), a `priority` that is not a JSON integer, and `worker` or `worker_since` as an input are `invalid_input`, and nothing is written. |
| `ticket save` | Required `--id`, `--input` with `observation`; optional `title`, `type`, `status`, `body`, nullable `project`/`team`, `deps` (string array or null), nullable `parent`. Omitted draft fields are filled once; omitted relationships remain unchanged. No `slug` or closure fields; lifecycle-closed tickets are refused. Amended 2026-12-04 by vh-4wqvr (front-matter metadata): optional `metadata`, a patch over the ticket's project-defined keys: a key sent is set, `null` removes it, a key left out stays. It is never filled from a read. Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): optional `queue`, `priority` and `assignee`, each a value or `null`: a key left out is unchanged, `null` removes it, and a value sets it. A key that is set again keeps its place in the file; a new one is placed as a new `deps` or `parent` is, before any key the same request's `metadata` adds. A save that leaves a key out keeps its value, valid or not, and nothing is corrected. The refusals of `ticket create` hold, `null` excepted, and `worker` and `worker_since` are refused as inputs. As for every ticket save, a stale observation answers `external_change` unless the committed file already holds what the save asks, and a save that changes nothing answers `already_applied`. Each of the three joins the request's digest only when the request carries it, so a request recorded before this Cycle replays its stored answer; the same request ID with another value is `request_mismatch`. |
| `ticket slug-assign` | Required `--id`, `--input` with `observation`, optional `initials`. Assign a generated code; a matching committed code is a no-op, a different held code is `slug_already_assigned`. Lifecycle-closed tickets are refused. |
| `comment list` | `--id` selects the parent item; return one flat, ordered list of roots and replies with parent IDs and depth, then visible malformed entries. Replies are not nested. Amended 2026-12-15 by vh-8t0q1: the data gains `problems` (required), `retire_pending` for a ticket the primary has closed whose still-active context is the copy read, and empty otherwise; the rule is `ticket show`'s. Human output prints it as a `Problem: retire_pending <path>` line before the index note. |
| `comment add` | `--id` selects item; input `comment_id`, `body`, optional `parent_id`, optional `created_by`. One comment file and one checkpoint, then publication by a merging synchronization of the item's context when a publication remote is configured; no-remote means `ok` with publication pending. A retry of the same request publishes without writing again. `created_by` is the caller's when given, else the Git identity. A lifecycle-closed ticket is `ticket_closed`. Amended 2026-10-30 by C4 (dogfooding; the owner's decision): only nonconforming content the comment depends on refuses it: the comment itself, its item, or its parent chain. Each refusal keeps the code it had before, such as `item_not_found` for a broken parent chain, `occupied_path` for a comment ID another file claims, and `recovery_required` for a nonconforming item in an existing editing context. Unrelated nonconforming files, such as Markdown files under `docs/` without Manyhands front matter, or another item's or another comment's files, do not block a comment. Amended 2026-12-04 by vh-4wqvr (front-matter metadata): optional `metadata`, an object of project-defined front-matter keys to set on the new comment; a `null` member is refused in an add. It travels in the request, like the body: a retry of the same request ID must send the same `metadata`. Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): in a registration with publication off the comment's publication is `not_requested`, with no pending reason: the answer is `ok`, `effects.publication` is `not_requested`, and the data's `publication` is `not_requested` (`comment_mutation.schema.json`, whose enum gains it) and `pending_reason` null. It is the answer before the comment's containment check, so a comment whose context moved before its publication step still answers it, and no remote row is made. Nothing is left pending: `operation list` shows nothing for it, and a replay of the request gives the same answer. `operation resume` of such a comment answers `publication_off`. Amended 2026-12-15 by vh-zt1hj: the data gains `primary_merge_conflict` (`comment_mutation.schema.json`, required): null, or the warning `{ "type": "primary_merge_conflict", "paths": [...], "pull_request": ... }` when the comment's synchronization published the branch without merging the primary into it because that merge conflicts, as `item sync` does above. A record stored before it existed reads null. Human output adds `Primary merge conflict: none` and, for a warning, the note of `item sync`. |
| `item sync`, `repo sync` | Deliberate item-context or primary synchronization; no input. Divergent history is merged with ordered parents, never rebased or force-pushed: an item syncs its remote context, then primary. Unsaved caller files are not implicitly submitted. A conflict stops with `recovery_required` and names its operation and next step in data. A remotely deleted item branch is `remote_branch_deleted`; only `item republish` recreates it. Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): in a pull-request repository (`configuration.integration` is `pull_request`) `repo sync` is pull-only: it fetches and fast-forwards a local primary the remote is ahead of, and never merges or pushes the primary. It answers as a direct-mode fast-forward-only sync answers: `already_applied` with `effects.publication` `current`. A local primary that has commits the remote lacks (ahead or diverged) is refused with `primary_has_local_commits`: blocked, exit 3, no recovery action, every effect `not_requested`, nothing pushed, and the refusal ends its operation and holds nothing, so the next `item sync` is not `busy` and the same request retried answers the same. Its `data` is `{ "type": "primary_local_commits", "local_commits": [{ "oid", "summary" }], "complete" }`: up to 20 of the local commits, newest first, with the full 40-character `oid`, and `complete` is false when more exist. Human output prints `local commit: <7-character oid> <summary>` for each and `note: more local commits are not listed` when `complete` is false. Amended during execution, 2026-11-24: a refusal right after the plan leaves the local primary unchanged. A refusal at the push step, when the push endpoint does not hold the fetched primary, comes after the local fast-forward (the local primary is at the fetched remote primary) and pushes nothing: with no primary at the push endpoint the list is the fetched primary's newest commits (up to 20, `complete` false if there are more), with a push endpoint behind the list is the commits it lacks, and with a push endpoint ahead the list is empty and `complete` is true. In those cases the person has no local-only commits; human output prints `note: no local-only commits are listed; the push endpoint is out of step with the fetch, so run repo sync again` for an empty list, and running `repo sync` again with a new request ID fetches again. The way out is Git work outside Manyhands: move the commits to a branch for a pull request. A direct-mode repository is unchanged, and an operation keeps the mode it began with on every later call. `item sync` is unchanged, and so are close and promote until Wave 06's later Cycles. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): `item sync` of a ticket in a pull-request repository, when it publishes or finds current a branch whose ticket holds a provisional closure, answers with the data `pull_request_link` (`{ type, pull_request }`, schema `pull_request_link.schema.json`) and records the link for the item; every other `item sync` answer keeps its data. A remote synchronization of a ticket context, in either mode, never publishes a head whose ticket lacks a closure that the primary it fetched holds: a clean merge is given that closure, and a fast-forward, or a head the remote already has, answers `ticket_closed` (blocked, exit 3, no recovery action), which ends the operation. When the only conflict of the context's merge is two different closures in the ticket's file and the fetched primary holds none, the synchronization settles it itself by keeping the remote branch's closure. Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): the rule above for a closing ticket gains a document arm. `item sync` of a document context in a pull-request repository with a publication remote, when it publishes or finds current the branch (not a republish), this clone has a link row for the document, and the primary does not hold the document after the synchronization (the full content proof, as `document promote` judges it), answers with the same data `pull_request_link`, built from the row's link. The document arm reads the row and never writes it, so `given_at` is not renewed and no row is made for a document that has none: this changes the sentence above that records the link for the item, which holds for a ticket only. Every other `item sync` answer of a document is unchanged, and `pull_request_link.schema.json` describes the link of a ticket or of a document. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): every Manyhands move of the local primary records `merged_at` for each item whose done state arrived in the moved range, and `repo sync` is one: its clean fast-forward, its restart of an interrupted synchronization and both stages of a divergence's reconciliation, for the primary target only. The record is made once the move has succeeded, outside the move's own transaction, and a failure to record is dropped and never changes the answer. `repo sync` reports no arrivals (only a poll does), so a later poll lists none for a range it moved, and a resume that skips the move records nothing. `item sync` of a context never moves the primary and records nothing. Amended 2026-12-15 by vh-zt1hj: a conflict between the primary and the item's branch no longer stops it; the branch is published as it stands and the answer carries the warning `primary_merge_conflict` (`schemas/v1/primary_merge_conflict.schema.json`: `{ "type": "primary_merge_conflict", "paths": [...], "pull_request": ... }`, the conflicted paths sorted, no content). The answer is otherwise a publication's, and the data is the warning's in place of the data of an `item sync`; the `pull_request` member is the pull request link the `item sync` would have given in the warning's place (as `pull_request_link` carries it, and the ticket's link is recorded as before), or null when it gives none, so the warning never withholds the link. A warning that was retried or resumed after an interrupted push is the same warning. Human output prints the note `published without merging the primary: it conflicts with this branch in <paths>; merge it before the branch is closed.`. Nothing remembers it: the next `item sync` tries the merge again. A conflict with the remote's copy of the branch, and `repo sync`'s, stop as before. |
| `item republish` | `--id` selects item; no input. Confirmed. The preview, from stored deletion evidence, names the branch, the remote, the last published commit and the local commit; confirming pushes exactly that local commit and integrates nothing. Without deletion evidence the preview is a no-op that says to run `item sync` first. A lifecycle-closed ticket is `ticket_closed`. |
| `document promote`, `ticket close` | Exact item effect preview and confirmed integration/publication/cleanup. CLI callers save drafts first; final domain checkpoint still handles required lifecycle metadata. Amended 2026-11-03 by C5 (decisions 6, 8, 9 and 33; R-2, R-3, R-4; the C5 design's verb sections): required `--id`, no input (R-2). `--prepare` returns the preview: kind, item, slug for a ticket that has one, branch, primary, remote, the context and primary commits, the whole branch's path changes, the planned integration, publication and cleanup and, for a closure, the planned `closed_by` and whether it is `record` or `existing`; no title, body or content. A blocked prepare names every blocker in `data.blockers`: `identity_required` alone with `repo.identity_set`, `ticket_closed` for an already closed ticket, else `recovery_required` with `repo.inspect`. Amended 2026-11-07 by vh-hyksw: the new blocker `history_unresolved` names `remote history` in human output, and `item resolve-history` is its way out. While an unfinished parent that a new request cannot supersede holds the item, a prepare is `recovery_required`, naming the holder's `request.retry`, or `operation.resume` when no record holds it (decision 33). `--confirm` executes what was consented to, as Wave 02 Cycle 09's D6 binds it: with a remote, the item's change set and the D2 relation, not the moving OIDs. Consent expires ten minutes after creation, and once accepted stands for that request. Both use the repository's configured identity only, and no `closed_by` input (decision 6). The result's data is the lifecycle DTO: `recording`, checkpoint, integration, publication and cleanup with their pending reasons, `blockers`, and for a closure `made_ready` (`{id, slug}` entries) with `made_ready_state` (`current`, `index_pending`, `index_unavailable_final`, `not_computed`, `not_applicable`), as the [relationships RFC](ticket-relationships-and-short-codes.md#queries) defines it. With no publication remote both exit 0 with publication pending, and a later `repo sync` publishes. Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): not in a pull-request repository, where `repo sync` is pull-only and publishes nothing; close and promote still publish the primary there until Wave 06's later Cycles change them. Sending the same request again continues an unfinished operation under its operation ID, also after `cancelled` (decision 8), and repeats no merge, checkpoint or push already done. See [C5 evidence and known limits](#c5-evidence-and-known-limits). Amended 2026-11-22 by vh-f3wts (`01M7RDVNZDCCVSMWHDY9503852`; the fast-writes design's decision 34 and planning amendment P-1): behind a live index hand-off of a sync of their own item, or, for any close or promotion, of the primary, they wait up to 5 seconds as the other per-item writers do, then answer `busy`; a stale one is answered at once, `recovery_required`. Met at the item's context child, that stop comes before integration; met at the primary's publication, the work is merged and the publication stays pending `busy`. The cleanup checks the worktree in full inside its removal. When the remote branch is to be deleted, it also checks the worktree in full before it reserves the remote, and checks its head and status just before the delete: whatever the full check refuses that is already there, a dirty worktree, an ignored nested repository or an unreadable directory, stops the close before the delete with nothing reserved, as before. Dirt that comes after the reservation still stops it before the delete, with the reservation kept (below). An ignored nested repository or an unreadable directory that appears after that first check, which a head-and-status check cannot see, stops the close only after the remote branch is deleted: the work is merged and the publication done, the cleanup is pending (`context_changed`), and the operation stands at `worktree_removing` (its `state` in `operation list`), not `remote_deleted`. Once what appeared is gone, a retry finishes the cleanup without a second delete. A worktree change that the full check refuses at removal stands at `worktree_removing` too. That stop after the delete keeps the cleanup's reservation of the remote, and so does any other stop of the cleanup once it has reserved the remote, the dirt found just before the delete and a worktree change refused at removal among them: until the same request finishes the cleanup, every local write in the repository and `index refresh` answer `recovery_required` naming the close's operation, and `poll once`, `item sync` and `repo sync` answer `busy`. A sync's hand-off that begins after the children and is still live when the cleanup's reservation has waited leaves the cleanup pending `recovery_required`, not `busy`: no cleanup answer can carry `busy` without a JSON change. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): while a setup is pending their prepare and their first call answer `setup_pending` (the gate below), as the envelope's code and not as an entry of `data.blockers`, and a change of setting is refused (`recovery_required`, naming the holder) while one of them is unfinished or accepted. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): in a pull-request repository (`integration` is `pull_request`) `ticket close` is the pull-request close and never commits to or pushes the primary; `ticket close` in a direct repository is unchanged, and `document promote` in a pull-request repository is the pull-request promote of Wave 06 Cycle 04, amended below. The pull-request close, the new `ticket withdraw-closure` and the new branch below are branch records of this same ticket-closure lifecycle (the Cycle's design, Parts D to F): the lifecycle's attempts, holds, cancellation, abandon, attribution and listing serve them. Its prepare reads local state only. The preview's data is tagged `pull_request_closure_preview` (schema `pull_request_closure_preview.schema.json`): the action (`close` or `new_branch`), the item and its slug, the branch, the primary and the remote, the context's and the tracking primary's commits, the closure (`record` with the `closed_by` text, or `existing`), `retired_context`, `unheld` and the `pull_request` link; its effects are `context_synchronized`, `closure_recorded`, `context_published` and `pull_request_link`, and for a closure the branch already holds only `context_synchronized` and `pull_request_link`. The consent digest binds the mode and the action, so a prepare made in one mode is `external_change` when confirmed in the other. Confirm synchronizes the ticket's branch with its remote copy and the remote's primary, records the closure on it as one commit, publishes the branch and answers with the data `pull_request_closure` (`action`, `closure` `{recording, closed_at}`, `checkpoint_oid`, `publication` `published` or `current`, `retired_context`, `pull_request`, `blockers`; never `closed_by`, a title or a body), and human output prints `closure: recorded <closed_at>`, `publication: <state>` and the link on its own line, as `pull request: <url>` or `open a pull request from <source> into <target>` when there is no URL. A ticket whose branch already holds a closure (its own earlier one, or another clone's) answers the new success code `already_closing`, exit 0, with the link and no closure commit. A ticket whose context's remote branch was observed deleted, and a ticket with no context, are closed through a new branch made from the remote's primary as last fetched, holding only the closure and keeping a provisional closure the old context held; the old context is retired locally, the preview's `unheld` lists each path the old branch holds that the primary does not (`not on <primary>: <change> <path>` in human output), and nothing on the remote is deleted or replaced. A remote branch that survives a merge is closed in place on that branch. The new blocker `remote_context_unmaterialized` (a remote tracking ref of the ticket's branch whose tip the tracking primary does not hold; way out `poll once`, and `repo sync` too, through the blocker `primary_ahead_of_remote`, when the local primary holds the tip) is a prepare's. A step that stops on its synchronization answers as `item sync` answers that stop, with the lifecycle's way out (the same request), and leaves the record unfinished: once its commit is written, the record holds the ticket against every other writer of it (saves, comments, `ticket repair`, `context retire`, the ticket's `context sync-local`, `item sync`) and against the poll, while its own publication goes on, and `item resolve-history` and a `conflict resolve` or `operation resume` of exactly its publication child pass the hold; a new request's prepare is `recovery_required` naming the holder, and its `next:` line names the holder's own verb (`ticket close` or `ticket withdraw-closure`) with the holder's request ID. `request cancel` and Ctrl-C answer `cancelled` and leave the record unfinished, as for a direct close, and the same request continues it. A branch record whose publication remote changed or is gone completes with `recovery_required` carrying the `pull_request_closure` data (`partial`, exit 4, once its commit is written; blocked, exit 3, before), its commit left on the local branch, and its way out is `manyhands-cli item sync --repo R --id I` once the remote is set. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): in a pull-request repository, the answers of a branch record (its preview, its confirm, a continuation, a stop, an `operation resume` that continues one) name the ticket's branch (`manyhands/ticket/<ID>`) and its worktree in `scope`, as `item sync`, `comment add` and `ticket save` do for the same commit; a direct close keeps `main`. Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): in a pull-request repository `document promote` is the pull-request promote and never commits to or pushes the local or the remote primary, so the Cycle 01 sentence above that promote still publishes the primary there no longer holds. A direct repository's promote is unchanged, and a direct promote accepted before the repository switched finishes in direct mode. The pull-request promote is a branch record of the document-promotion lifecycle (a `document_promotions` row of mode `pull_request`; the Cycle's design, Parts A to D) with one child, the document's context synchronization, and no integration, no publication of the primary and no cleanup: the lifecycle's attempts, holds, cancellation, attribution and listing serve it. Its prepare reads local state only and decides in this order: not a document and no context, as before; the blockers; a document the primary holds; a remote branch observed deleted; the situation `again`, when this clone has a link row for the document, and otherwise `first`. The blockers kept are `context_nonconforming`, `context_dirty`, `context_conflicted`, `primary_conflicted` (a merge, rebase or cherry-pick in progress at the root gives both of these two blockers), `conflict_pending`, `history_unresolved`, `primary_missing` (no tracking primary; a local primary is optional), `remote_context_deleted` and the hold of an unfinished promotion of the document. `primary_not_checked_out`, `primary_dirty`, `primary_ahead_of_remote`, `context_behind_remote`, `integration_conflict`, `document_invalid_after_integration` and `identity_required` are dropped, because nothing touches the primary. `history_unknown` does not block it, unlike the direct promote and a close, which keep it as a blocker (decision 35 below): the confirm's fetch settles the history. The preview's data is tagged `pull_request_promotion_preview` (schema `pull_request_promotion_preview.schema.json`): the item, its path, the branch, the primary branch, the remote, the branch's tip (`context_oid`), the remote's copy of it (`remote_context_oid`, null unless that copy is ahead of or beside the tip), the situation and the `pull_request` link, the row's for `again` and the one built now for `first`. Its effects are always `context_synchronized`, `context_published` and `pull_request_link`, and human output adds a `Situation:` line and the link's line. A document the primary holds answers `already_applied` at prepare, outcome `noop`, with no data and no record, and there is nothing to confirm; human output prints `the primary branch already holds this document`. The primary holds it when the content proof for the branch's tip passes against the tracking primary, or against the local primary when that is the tracking primary or behind it, and the remote's copy of the branch is absent, equal to the tip or behind it. So a squash merge counts, and an edit of a merged document does not count until its own pull request merges. The consent digest has its own domain and binds the mode, the item, the path, the branch, the primary branch, the remote, the tip, the remote copy's relation to it, the situation and the previewed link, and not the primary's moving commits. A confirm after a mode switch, a save, another clone's publication fetched, a link given, for `first` a change of forge setting or remote URL, or a merge that the primary now holds is `external_change` with nothing recorded, and a new prepare after a merge answers `already_applied`. Confirm synchronizes the branch with its remote copy and the remote's primary as `item sync` does (a merge of the primary into the branch can stop with `identity_required`), publishes it and records the link, and answers with the data `pull_request_promotion` (`item_id`, `publication` `published` or `current` and null when no child completed, `primary_holds`, `pull_request` and `blockers`; never a title, a body or a path) in every finished answer. `ok` is for `first`, with the link built when the record finishes from the remote's URL and the forge setting as they are then. `already_applied` is for `again`, with the same stored link, `given_at` renewed and the row's other columns unchanged, and `publication` `published` when the synchronization published a save and `current` when it did not. `already_applied` with `primary_holds` true and no link means the primary holds the document once the child finished, or when its fetch found the branch deleted, as after a forge merge between prepare and confirm; the link row is left as it is, for retirement. `remote_branch_deleted` means the branch was deleted and the primary does not hold the document; it deletes the link row, and its way out is `item republish` and then a new `document promote --prepare`, not the same request, since the record is finished. `recovery_required` with the blocker `history_unresolved` has the way out `item resolve-history`. A branch removed outside Manyhands before the child ran answers `external_change`, as Cycle 03 answers `ContextGone`, unless the primary holds the document. Human output prints `publication: <state>` when a child completed, then the link on its own line as `pull request: <url>`, or `open a pull request from <source> into <target>` when there is no URL, or `the primary branch already holds this document` when `primary_holds` is true. A step that stops on its synchronization answers as `item sync` answers that stop (a transport, key, host, `busy`, `push_rejected`, `poll_yielding` or `identity_required` stop, or a conflict), with that stop's own data, and leaves the record unfinished: the same request continues it, `request cancel` and Ctrl-C answer `cancelled`, exit 130, and leave it unfinished, and a new request's prepare is `recovery_required` naming it. An unfinished record holds what an unfinished promotion holds (the document's prepare, `context sync-local` of every item and a change of the repository's setting made in this clone) and every retirement path skips or refuses its document: the poll's `--retire-completed` skips it, and `context retire` and the desktop's retirement answer `recovery_required` naming the promotion's operation (its operation ID is `data.blocker.operation_id`), not its request. A re-run continues over its child's own moves (a fast-forward to the remote's copy, the child's merge commits, a conflict's resolution). Before any attempt of the child pushed, a commit the child did not make (a save, a commit made with Git, a poll's fast-forward to another clone's publication), or a publication remote whose name or endpoint differs from the one the record began with, ends it as a refused record, `external_change`, and publishes nothing. A context branch removed before the child ran does not: RR7 ends the record with an answer, an ended record and not a refused one, `context_gone` (answered `external_change`, by the answer above) or, when the primary holds the document, `primary_holds` (answered `already_applied`). That end comes only while no conflict holds the child (K-19): a conflict retains the child, which cannot be let go, so the promote answers `recovery_required` and waits, and restoring the branch and its worktree lets the conflict's way out continue; it waits the same way while the acknowledgement of an unowned child's cancellation fails, until it succeeds. Once the child has completed, the record finishes with no network, no check of the remote and no live configuration, and a `request cancel` that lands then is not honoured. A child held by a conflict or an identity window continues to its own end by its way out, whatever changed since consent, and the record then finishes. While a conflict holds it and the configured publication remote differs from the child's, the conflict verbs refuse and the record waits until the remote is configured back; a change of the remote's name, of the main branch or of an endpoint that a poll or a synchronization registers makes the conflict impossible to resolve or resume (`conflict abandon` still gives it up; the record then waits), while a change that forgets nothing (a key change) leaves it resolvable, as any conflicted synchronization is (vh-zn1fd, 2026-12-29). The record waits the same way, until the remote is configured back, for a rename of the publication remote while an attempt of a stopped child may have pushed (K-20). A finished answer replays from its stored envelope, and a replay whose envelope was lost is rebuilt from the record's answer code, with the link row as it is then. Once the document's branch is retired, a same-request replay of a finished answer answers `recovery_required` unless the primary holds the commit the answer names: a merge commit or a fast-forward replays, and a squash does not. The vh-f3wts amendment above, on a live index hand-off of the primary, does not apply to the pull-request promote, which writes no primary: its exit owes only the document's context, and a document has no comment-publication blocker, as the direct promote has none. The recoverable answers of the pull-request promote have no row of their own in the [recovery tables](#recovery-tables). Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): a direct close's or promote's integration, when it merges (the local primary moves to its merge commit), records `merged_at` the same way, with the record's operation ID and the primary as it was before the merge as the range's start; an integration whose work was already contained moves nothing and records none, and neither verb reports arrivals. A pull-request close or promote moves no primary and records nothing. Amended 2026-12-30 by `01M7FBRBN04QACSCZV6KX0WMR3` (vh-nkp8c), an addition within v1: each entry of a preview's `changes` gains `added_lines` and `removed_lines`, the lines the same base-to-result diff adds and removes in that path, both integers (zero is a count) or both null for a binary file. They follow from the two trees whose entries the confirmation's digest already binds, so the digest does not change. The `unheld` lists of the cleanup and pull-request previews are unchanged: their entries carry a path and a change only. |
| `ticket withdraw-closure` | Withdraws a ticket's closure from its branch, in either mode, in a repository with a publication remote (`publication_remote_required` otherwise): required `--id`, no input, `--prepare` and `--confirm` as `ticket close`. It writes a commit that removes the closure and publishes it, never touching primary. A ticket whose branch holds no closure answers `already_applied` at prepare with nothing to confirm; a closed primary is `ticket_closed`. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): the verb is new in this Cycle and is delivered under the label `C5`. It is confirmed, takes `--repo`, `--id`, `--request-id`, `--prepare` and `--confirm`, refuses `--input`, and runs a branch record of the ticket-closure lifecycle whose action is `withdraw`, in either mode, with the catalog's autonomy column of `ticket close`. Its prepare answers `publication_remote_required` for a repository with no publication remote, before the hold below is read; `ticket_closed` (blocker `already_closed`) when the local or the tracking primary holds the closure, since withdrawing it would be a reopen; `recovery_required` naming the holder's request while an unfinished close or withdraw holds the ticket (decision 33), before `already_applied` can be answered; the closure blockers of `ticket close` where they apply; the blockers `context_missing` (a ticket with no context) and `remote_context_deleted` (a context whose remote branch was observed deleted; way out `item republish`); and `already_applied` (outcome `noop`, no data) when neither the context's ticket nor the tracking ref's holds a closure. When only the tracking ref's ticket holds a closure the withdraw is offered, and its context child brings the closure in. The preview is the `pull_request_closure_preview` of `ticket close` with the action `withdraw`, the closure `existing` and `pull_request` null; its effects are `context_synchronized`, `closure_withdrawn` and `context_published`. Confirm synchronizes the branch, commits the ticket without `closed_at` and `closed_by` (`Withdraw closure of ticket <ULID>`) on the branch, publishes it and answers `ok` with the data `pull_request_closure` (`action` `withdraw`, `closure.recording` `withdrawn`), the link record's link or null; the ticket then reads `open`, its dependents read blocked by `open_dependency`, and the link record is kept. It answers `ticket_closed` when the tracking primary holds the closure at step 3, also when the forge merged it while the withdraw ran (the withdraw's publication is then refused, or its merge of the primary restores the closure), and `remote_branch_deleted` when its publication meets a deleted branch (the withdraw stays on the local branch). Each of these in-run answers is blocked (exit 3) while nothing is written, and `partial` (exit 4, `effects.checkpoint` `committed`, and for `ticket_closed` an empty `blockers`) once the withdraw commit is written. Its stops, hold, cancellation and resume are `ticket close`'s. |
| `index status` | Inspect cache freshness; no mutation input. |
| `index refresh`, `index rebuild` | Required `--repo`; no `--input` or `--id`. Explicit local scan/rebuild, with `--request-id` for JSON/noninteractive execution. Never fetch or rewrite canonical state. Rebuild supports explicit root after cache loss. Amended 2026-11-21 by vh-f3wts (`01M7RDVNZDCCVSMWHDY9503852`; the [index RFC](repository-index-persistence-and-refresh.md#per-context-indexing-amended-2026-11-21)): `index refresh` observes only the contexts whose stored basis no longer matches the disk, that are dirty or owed an indexing, that are new or have no stored basis, that hold a transient problem, or that record a file modified in a later second than they were indexed in; the others are not read. It observes with no lease held, then checks again and stores under the lease; a context that moved in between is left dirty and the refresh answers `busy`, and the next refresh observes it. A change after its first step to a context that step found unmoved is seen by the next refresh, as a change after the refresh would be. It goes on past an item's pending row that owes only its index hand-off, indexes that row's contexts and leaves the row open for its own `operation resume` or retry; a row still mid-write, and a pending row of the whole repository (such as `context sync-local`'s or the refresh row of a crashed `folder create`, `document promote` or `ticket close`), still hold it as before. `index rebuild` is unchanged. |
| `item resolve-history` | Amended 2026-11-07 by vh-hyksw (the remote history repair). `--id` selects the item and `--as publish` records its context as never published, so that `item sync` publishes it; `--as release` is refused (`invalid_input`) and names the desktop's context release. Confirmed. A context the remote has is a no-op (`already_applied`); one published and then seen gone is `remote_branch_deleted`, naming `item republish`. The choice is the owner's: it is recorded as an explicit never-published row; resolving the last unresolved context clears the repository-wide cache-loss flag in the same transaction. If the flag is set but no contexts are unresolved, `remote resolve-history` clears it. Marker retirement follows the commit; the marker is retained while another repository remains flagged. |
| `poll status`, `poll configure`, `poll pause`, `poll resume`, `poll once` | Durable policy and observed results; configure input `interval_seconds` in 60–3600. Once is explicit remote polling, not synchronization. No process discovery or worker control. Amended 2026-11-03 by C5 (decisions 5, 11, 15, 24 and 28; R-16, R-17, R-18): the four mutations are unconfirmed. Default `poll once` is one explicit fetch, clean fast-forward, materialization and index pass, which runs while paused or disabled and never pushes, checkpoints, merges or cleans up; a completed poll is `ok`, exit 0, with each target's `{target, kind, item_id, disposition, before_oid, after_oid}` in its data (no slug, R-17), dirty, diverged, malformed and deleted targets preserved and marked there (R-16). Amended 2026-11-06: **only** explicit `--retire-completed` adds guarded local retirement under the contract below; default/automatic mode remains non-destructive. Amended 2026-11-07 by vh-hyksw: a context that was never published, and is absent from the remote, reports the disposition `unpublished` (`item sync` publishes it); `history_unknown` is kept for a context whose history the evidence says is unknown. A poll's transport, key, unlock or host stop is final, and a new request polls again (R-18); a fetch meeting a held repository lease answers `busy`, and the same request polls (decision 24). No publication remote is `publication_remote_required` with nothing written. `poll configure` sets the interval, `poll pause` sets the pause, and `poll resume` clears it and any stored deadline so an eligible poll is due (decision 11), leaving the stored backoff value and the recovery suspension, which no CLI verb clears (decision 5). Each writes one field in its request's own transaction: a committed request replays, and one that never committed is a new write when resent (last commit wins, decision 15). Already so is `already_applied`, exit 0. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): for a repository whose setup is on another remote (every first-time setup, and a change that names a first or a different remote) `poll once` runs the setup poll: instead of today's poll for a first-time setup, and after today's poll of the current remote (with `--retire-completed` passed to that poll) for a change. A change on the same remote keeps today's poll alone, which fast-forwards the primary, and its completion is not reported. The setup poll reads the remote's primary and answers `ok`, exit 0, with data `setup_poll` (`{ type: "setup_poll", setup_id, outcome, integration, differs, pull_request }`), and the request is finished. `outcome` is the first that holds of: `not_published` (the setup is recorded and not on the remote; nothing is connected to), `configuration_invalid` or `primary_differs` (the remote's primary holds a configuration that cannot be read or names another primary branch), `branch_deleted` (the setup branch is gone and the primary does not hold the setup: cancel it), `waiting_for_merge`, `waiting_for_checkout` (the root is not on the primary, or not clean, untracked files counting, or the setup branch is checked out in a worktree), `diverged` (the local primary has commits the remote's lacks) and `activated`. On `activated` the local primary was fast-forwarded to the remote's, the remote-tracking ref set, the repository registered as a direct enable plus a remote selection of the merged configuration would, and the setup's record and local branch removed, with `integration` the merged mode and `differs` true when the merged file is not the one the setup intended (the merged one is in effect); a merge commit, a squash and a fast-forward of the setup commit each activate, and the remote's setup branch is left (the person's, or a later Cycle's, to delete). A setup the local primary already holds is finished by any poll, and by the gate, without being reported. A key, unlock, host or network stop is final as every poll's is, and a new request polls again. The setup poll reserves no remote operation row, so `operation list` shows none for it, and `request cancel` reaches it at its safe points. A first-time setup's poll records its attempt and next eligible time in the polling state, so the desktop schedules it by the repository's policy, and activation clears it. Human output prints `Setup: ` with the outcome in words and, while waiting, the pull-request link. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): the data gains a sixth field, `merged` (the closed output data table below): an array of `{kind, item_id, merged_at, made_ready, made_ready_state}`, ordered by kind and item ID, with one entry for each item whose done state arrived in this poll's own move of the primary (a ticket whose closure the new primary holds and the old one did not, a document whose content it holds anew). It is empty for a poll that moved nothing and for an answer stored before this field existed. `merged_at` is the committer time of the newest first-parent commit of the moved range that changed the item's file, in RFC 3339, UTC, whole seconds. For a ticket `made_ready` lists its direct dependents that the index reads as open with every dependency closed, read after the poll's refresh and in ID order, and `made_ready_state` is `current` when that refresh completed and `index_pending` (with `made_ready` empty) otherwise; both are null for a document. A poll that stopped or yielded after its move lists none of its arrivals, and a replay whose stored answer was lost rebuilds the list from the rows then recorded, which a later arrival of the same item may have replaced. A retiring poll builds the same list from the same rows when it freezes its summary, and freezes it with the summary, so every replay answers the same. Human output prints, after the targets, `merged: <kind> <item_id> at <merged_at>` for each entry and, under a ticket's, `  made ready: <id> <slug>` for each dependent, or `  made ready: <state>` when the state is not `current`. Two dispositions join the target dispositions, `merged` and `unheld`, and a ticket's `closed` now needs the content proof as well as the closure, in either mode (a departure from "direct mode stays as it is"). After the primary has moved, each context is classified against the local primary: a ticket whose local primary copy holds the closure, with its remote branch observed deleted, is `closed` when the proof that the primary holds all the branch holds passes, `unheld` when the proof finds a content mismatch, and `closed` as before when the proof cannot be decided (a shallow repository, missing objects, unrelated histories, several merge bases or an invalid primary copy, or an unreadable local branch); a document with its branch observed deleted is `promoted` when the proof passes and `remotely_deleted` as before otherwise; and a ticket or a document of which the primary holds the done state while its remote branch is still present and the context's local tip equals its remote tip (read before the poll moves that context) is `merged` when the proof passes, a ticket is `unheld` on a content mismatch, and an undecidable proof keeps it `current`, as does a document whose proof fails. A document is never `unheld`, because the poll cannot tell a squash after which the primary moved on from an edit in progress: such a document reads `current` (its branch kept) or `remotely_deleted` (its branch gone), and `context cleanup`'s preview shows what the primary does not hold. A context with local commits reads `local_ahead` or `diverged` as before. While the root checkout is off the primary or not clean the primary does not move, so nothing is recorded and nothing new reads `merged`, `unheld`, `closed` or `promoted` until the root is back. Retirement (`poll once --retire-completed`, `context retire` and the desktop's) acts on `closed` and `promoted` only, so a poll never retires a `merged` or `unheld` context; its way out is `context cleanup`. The guidance is fixed: `merged`, "Done on the primary while its remote branch remains: run context cleanup to delete the branch and retire the context."; `unheld`, "Closed on the primary, but its branch holds changes the primary does not: review them with context cleanup --prepare." A ticket whose direct close is still in progress (the primary holds its closure and its remote branch is not yet deleted) may read `merged` in a poll during that window, and nothing acts on it. A setup's activation fast-forwards the local primary, and records `merged_at` as every Manyhands move of the primary does (with a new operation ID, since an activation has none), but its answer reports no arrivals. **The checkout warning.** The human output of `poll once`, and of `poll once --retire-completed` after its embedded poll's primary target, adds the line `  merges into <primary> are not noticed until the root is on <primary> with no changes` when the root checkout is not on a clean primary. The CLI reads the checkout as it renders the answer, not the disposition (`inaccessible` also comes from the obstruction scan), so a checkout changed since the poll, and a replayed answer, print it as it is then, and under `--retire-completed` the line is read live though it is printed under the frozen report's heading. The JSON does not change. |
| `operation list`, `operation show`, `operation resume` | Inspect/reconcile or deliberately resume one operation ID. List returns every stored operation that resume could act on or that still has work outstanding; show finds any stored operation, finished or not. Resume never infers permission for a different target/action. Resume takes no input. Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): a resume that takes up a pull-only `repo sync` (one begun in a pull-request repository, which keeps that mode on every call) can answer the same `primary_has_local_commits` refusal with the same `primary_local_commits` data as `repo sync` does, because the pull-only check runs on every call of the operation. It publishes a comment's pending publication, by the comment's operation ID or its synchronization's, without writing it again. Amended 2026-10-30 by C4 (Task 4b's ruling): a fenced comment publication, such as one held for a key whose selection then changed, answers `external_change` by either ID, as a fenced synchronization does, and the `comment add` request's own next call settles it. Resume publishes a resolution or an accepted outside repair, and passes a local-context sync to the gate's routing. `request cancel` does not reach it; Ctrl-C does. Amended 2026-11-03 by C5 (decision 19; R-30 to R-36): an unfinished `document promote` or `ticket close` that an accepted request holds answers `original_request_required`, naming that request, which continues it; with no record holding it, resume continues it with the record's consent, and its data is the lifecycle DTO, made-ready included. A stop it cannot get past offers `operation.resume` and `repo.inspect`, after letting a child with nothing to lose go (decision 19). A complete parent is `already_applied`; an ended or superseded one is `invalid_input`. A `poll once` an accepted request holds names that request. `request cancel` of a resume is `requested: false` (R-34). Amended 2026-11-04 by D5 (decision 10; its library part L2): `operation list`, and `repo status` with it, lists every unfinished, non-refused promotion or closure parent, held or not, with `next_action: resume`; refused and finished parents list none. Amended 2026-11-21 by vh-f3wts (`01M7RDVNZDCCVSMWHDY9503852`; the [index RFC](repository-index-persistence-and-refresh.md#index-steps-and-pending-rows-amended-2026-11-21)): resuming a local operation that owes only its index hand-off indexes the contexts its row recorded when it was begun, and nothing else; a recorded context that is gone counts as indexed, and its rows are deleted. Folder create's refresh row records the primary, so its resume indexes the primary alone. Amended 2026-11-22 by vh-f3wts (`01M7RDVNZDCCVSMWHDY9503852`; the fast-writes design's planning amendment P-4 and its Phase 3): a sync's index hand-off is a row of its item, with the target `synchronization-index-v1/<kind>/<item>/<oid>` (or `synchronization-index-v1/primary/<oid>` for the primary), that records the one context the sync changed or published; its resume, by the synchronization's ID, or a retry of the sync's request indexes that context alone, and completes the row with nothing observed when the context's stored basis still holds and it is not marked dirty. The exit row of a `document promote` or a `ticket close` is recorded as owing its contexts before it is claimed (once integrated, the primary and the item's context; before, the contexts its children still owe), so its resume indexes those alone. A row that records none (one an older build began, or a row of `repo enable` or of a remote command) is handed off to a refresh of the whole repository, as before. A refresh or poll that indexed those contexts meanwhile makes them read current, but does not complete the row: it stays listed until its own resume, or a retry of its request, completes it (design decision 32). Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): an operation that a setup request holds (the local row of a `repo enable` or `remote select` that recorded a setup) answers `original_request_required` to a resume, naming the request, and the same request continues it. A `repo setup-cancel`'s local row has the action `cancel_setup`. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): a branch record (a pull-request `ticket close`, a `ticket withdraw-closure` or a new branch) is a `ticket_closures` row, so `operation list` and `operation show` list it as a `close` with its step (no new action), and its live child on its own row with no next action, as a direct close's is. A resume of a branch record that its accepted request holds answers `original_request_required` naming that request, as for a direct close; a record no request holds keeps the direct close's path (`busy` naming another live holder, otherwise it is continued, in the record's own verb), and the answer of a resume that finishes a branch record is the `pull_request_closure` data. Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): a pull-request `document promote` is a `document_promotions` row, so `operation list` and `operation show` list it as a `promote` with its step (`confirmed` or `context_synchronized` while it is unfinished) and its live child on its own row with no next action, as a direct promote's. A resume of one that its accepted request holds answers `original_request_required` naming that request, and the answer of a resume that finishes one is the `pull_request_promotion` data. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): an unfinished `context cleanup` is a lifecycle record of the action `cleanup`, and `operation list` and `operation show` list it, with or without a reservation row, as a `close` (a ticket) or a `promote` (a document) with its step (`confirmed`, `remote_deleting`, `remote_deleted`, `worktree_removing`, `worktree_removed` or `branch_deleted`) and the attribution's `command` `context cleanup`. They also list a cleanup record that was abandoned while its reservation row is still in a reservation phase (a row a lost process stranded), with no `next_action` (no resume is offered), until `operation abandon` of its operation ID ends that row; the request that held the cleanup was finished by that earlier abandon, so sending it again only replays `external_change`. This is the listing rule of the 2026-11-04 amendment above (every unfinished, non-refused promotion or closure parent, held or not) applied to a cleanup record, with the stranded abandoned record added. A resume of an unfinished cleanup continues it as the same request would, and answers with the data `context_cleanup`; one that its accepted request holds answers `original_request_required` naming that request, as for a close. Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr): an unfinished `agent add`, `agent save`, `queue add` or `queue save` is a local row of the action `write_definition`, which `operation list` and `operation show` list with its step (`definition_intent` or `definition_committed`); a resume of one that its accepted request holds answers `original_request_required` naming that request, until the write's index hand-off has begun (decision 14), and the same request finishes it (see [Definition writes](#definition-writes)). |
| `operation abandon` | F2's confirmed abandonment of a pending local operation; closes its journal record without changing files. No input. A remote operation's ID is `invalid_input`, and a pending remote conflict is not abandoned by it: `conflict abandon` gives it up (below; `01M4H33R34Z7C7EEKTY1ZCT950`). A local-context sync goes to the gate's guarded abandonment. Amended 2026-11-06: a retirement-owned pending local operation instead uses the confirmed preserving/index settlement below, retains the old request identity and every residual resource, and releases its blocker only after atomic finalization. No completed-child whole-pass abandon handle. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): `operation abandon` reaches a `context cleanup`'s record, and no other lifecycle record (a close, a withdraw, a new branch and a promotion are finished by their own verbs, as above). It reaches the record at `confirmed` (the remote branch was not deleted) or `remote_deleting` (a delete may have been sent), with or without a reservation row, with the row active or fenced, and an `abandoned` record whose row a lost process left in a reservation phase. Its preview is the generic operation-abandon preview with the single effect `operation_closed`: `action` is `close` (a ticket) or `promote` (a document), `state` is the record's step (`confirmed` or `remote_deleting`, or `abandoned` for a stranded row, of which only the row is ended), `step` is the row's step, `request_id` the request that holds the operation, and `files_changed` and `git_state_changed` are false. Its confirmation binds the operation, its kind, the step, and the row's phase, epoch and generation. A prepare or a confirm answers `busy`, naming the operation, while a live process holds the row. A confirm, under the repository lease in one transaction, re-reads those, marks the record `abandoned` with `external_change` as its stored answer, ends an active or fenced row as a supersession ends one, and finishes the request that holds the operation with that same answer, without releasing it. Nothing Git holds is touched: the context, its branches and the remote's branch stay as they were, and the next poll reads the context as it then is. The answer is `ok` with the operation data (`operation_mutation.schema.json`) with `action` `close` or `promote`, `state` the step the record stood at (`remote_deleting` says the remote's branch may have been deleted, `confirmed` that it was not), `step` the row's, `paths` empty, `committed` false and `released_request_id` null. The `action` enums of the preview and of the answer gain `close` and `promote`. From `remote_deleted` on, once the delete was observed, it refuses with `recovery_required` naming the request that holds the cleanup (or `operation resume` when none does), because that request finishes the local retirement with no connection, also after a configuration fence. The abandoned request, sent again, answers `external_change` with nothing done, and a new prepare starts over. `reservation::abandonable`, the path that reaches a synchronization, is unchanged and still answers false for a cleanup's row. Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr): `operation abandon` reaches a stopped definition write as it reaches any local operation, with the action `write_definition`; before its commit nothing is left, after it the commit stands, the answer's `paths` name the definition path when its index entry or file differs from the commit, and an approval not yet recorded is not recorded, so the file waits for `factory approve`. |
| `request show`, `request cancel` | Required `--request-id`, refuse `--repo`; inspect the request's state/result or request safe-point cancellation. Accepted local C2 requests report `requested: false`; this does not interrupt their process. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): a `repo enable` or `remote select` request that recorded a setup stops at no safe point, so `request cancel` asks nothing of it (`requested: false`); the verbs that end the setup finish it (`repo setup-cancel`, `repo remove`, completion). |
| `conflict show`, `conflict resolve` | Select a remote synchronization's operation ID, a comment's operation, or a `document promote` or `ticket close` operation, which names its context child (amended 2026-11-03 by C5, decision 34); a local-context sync's is `invalid_input`. Show is a read: no request ID, `--prepare` refused. It reports the state, next step, observation and each path's token, kind, structure and, for an item's path the library reads as UTF-8 text, base/local/incoming sides, as `content_available` says. Resolve takes input `observation` and `resolutions`, one `{token, source}` per conflicted path, then publishes under the same request. See [Conflict and cancellation behavior](#conflict-and-cancellation-behavior). Amended 2026-12-29 by vh-zn1fd (`01M8EAKJPNER2P0G9MS8V6187N`; design `docs/plans/2026-12-28-giving-up-a-pending-conflict-design.md`, "Carrying a conflict into a new generation"): a conflict keeps its own configuration generation and is accepted by its own `conflict resolve`, its resume and its resolution's continuation under a newer one when every fence since carried the evidence: a key change, or a configuration that could not be read, forgets nothing; a change of the publication remote's name, of the primary branch or of a fetch or push URL forgets, and so does a generation an older build advanced and a conflict that was pending when the record of carried generations began (each can only be given up). A configuration that names no publication remote now has the same answer. A conflict that is not accepted answers `recovery_required` to `conflict resolve`, `operation resume`, `item sync` and `repo sync` with a message saying the configuration changed and offering `conflict.show` and `conflict.abandon`, and `conflict show` reports it with `next_action` `abandon`. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): the record's ID of a pull-request `ticket close`, a `ticket withdraw-closure` or a new branch maps to its current child, in either of its two child slots: the context child before the record's publication child exists, the publication child after it, and the child's own ID maps back to the record. Amended 2026-12-30 by `01MB3M6MRDK9Q913J1YCKW0RG2` (vh-r0erf), an addition within v1: `conflict show` gains `merge_base` (the merge base commit of `local_parent` and `incoming_parent`, or null when they have none; a settled read gives it too, from the operation's recorded parents) and each of its `paths` gains `local_change` and `incoming_change`, and the local sync inspection (`context inspect-local`) gains `merge_base` and each of its `paths` gains `context_change` and `primary_change`. A change is `{author, at}` or null: `author` is `Name <email>` of the newest commit on that side, not reachable from the other side's tip, whose entry for the path differs from every parent's, so a merge that only brought in the other side's version names no author; `at` is that commit's time in UTC to the second, in `closed_at`'s format. It is null when no commit of that side changed the path. The changes of a path come only with a live conflict's paths. They carry no content. `schemas/v1/conflict_side_change.schema.json` is the new schema; the other schemas and the goldens list the fields. |
| `conflict abandon` | Added 2026-12-28 by `01M4H33R34Z7C7EEKTY1ZCT950` (design `docs/plans/2026-12-28-giving-up-a-pending-conflict-design.md`; `delivered_by` C4). Gives up a pending synchronization conflict, which `--operation-id` names as `conflict show` takes it (a synchronization's ID, a comment's, or a `document promote` or `ticket close` operation, which names its context child). Takes `--repo` and `--operation-id` and refuses `--input`. Confirmed: its preview (`conflict_abandon_preview`) reads local state alone and names the conflict, the item, the worktree, each path the merge wrote with whether it is conflicted, and the effects `worktree_restored` (listed when the merge is still installed), `conflict_closed`, `parent_waiting` (when the conflict is a promote's or a close's child) and `request_released`. The confirm, under the target's lease and the row's liveness check (a live holder is `busy`, naming it): proves again what the preview proved; puts the worktree and the index back at the item's last commit for the paths the merge wrote and removes the merge state (`MERGE_HEAD`, `MERGE_MSG`, `MERGE_MODE`) only when every such path is exactly as the merge wrote it and nothing else of the worktree or the index is changed; and in one transaction records the step as given up in a table of its own (the step keeps its phase), ends the row `cancelled` and releases its request. With the merge aborted already (no merge state, a clean worktree and index) it touches no file. It never contacts the remote, moves no reference and does not depend on the configuration generation. A refusal changes nothing: `worktree_not_clean` names the paths that differ in the answer's `data.paths` (`data.state` `worktree_changed`), or says the merge cannot be proven untouched (`data.state` `worktree_unproven`; a conflict installed before the install recorded the worktree: abort the merge with Git, then give up), `recovery_required` (`data.state` `resolution_in_progress`) says a resolution was already written, and an ID that reaches no pending conflict is `invalid_input`. A promote or a close whose conflict is given up is not ended: it waits, and submitting its request again continues it and meets the conflict again until the divergence is resolved. The answer is `ok` with the operation data (`operation_mutation.schema.json`): `action` the synchronization's, `state` `cancelled`, `step` `conflict_given_up`, `paths` the paths put back and `released_request_id`. |
| `context observe-local` | Required `--id`. Read the observation a local synchronization of the item's existing context takes: the context and committed **local** primary, with no fetch. It creates no context: an item with none is refused, and human output names `ticket save` or `document save`. No mutation options. Amended 2026-11-03 by C5 (decision 3). |
| `context retire` | C5 follow-up, approved 2026-11-04 and amended by D15 on 2026-11-06. Required `--repo`, `--kind ticket\|document`, `--id`; no `--input` or force. Uses the ordinary unconfirmed mutation driver; common `--prepare` / `--confirm` answer `not_confirmable`. Explicit guarded local retirement after a fresh authenticated observation; ordinary child request/operation recovery only. `poll once --retire-completed` explicitly opts into the live-only loop; the default poll and its untagged data stay unchanged. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): unchanged. It acts on a context the poll reports `closed` or `promoted` only. For one reported `merged` or `unheld` the way out is `context cleanup`, and an unfinished cleanup of the item holds it against `context retire`, which answers `recovery_required` naming the holder. |
| `context materialize` | Wave 07 Cycle 03 (vh-fz92n). Required `--repo` and `--id`; no `--kind`, `--input` or force; the ordinary unconfirmed mutation driver, so `--request-id` is accepted and common `--prepare` / `--confirm` answer `not_confirmable`. Creates `.manyhands/worktrees/<ID>` for the existing local branch `manyhands/ticket/<ID>` or `manyhands/document/<ID>` (the item's kind is the one whose branch exists), in any registration, publication on or off; it takes no remote-tracking ref and writes no remote table. It is a local operation of the same kind as `context prepare` (the library's, which has no CLI verb): the lease, the local row, the index hand-off and replay are the same. Answers: `ok` with `created` true and discovery `current`; `already_applied` with `created` false when the item's worktree is already there on its branch, and also when the same request is sent again after its answer was lost; `discovery_pending` (exit 4) when the index hand-off is owed, which the same request or `operation resume` finishes. The data is `context_mutation` (`{ id, kind, branch, worktree, created }`). Refusals, each with nothing created and no branch or row changed: `item_not_found` when neither kind's branch exists; `recovery_required` when both kinds' branches exist, when the branch's tip tree does not conform for its kind and ID, when an unfinished context retirement of the item or an unfinished poll materialization of it (`intended` or `branch_created`) exists, and when the branch is checked out in another worktree; `wrong_branch` when the root is not on its primary branch; `worktree_not_clean` when its configuration file has uncommitted changes (the root's other files may be modified); `ticket_closed` for a ticket closed on the primary or closed at its branch's tip in either mode; and the hold refusal of a branch record's hold or of an unfinished close, withdraw, branch, promote or cleanup record of the item (`recovery_required` naming the holder). Those holds and the closed-ticket check come before the existing-worktree answer, so a held or closed item is refused even when its worktree is there. A completed `poll once` materialization is ignored. A completed row that made its worktree records no checkpoint, so a lost answer runs again as a new request and answers `already_applied` with `created` false (the context is there either way). A completed row that did record its checkpoint is answered from the worktree, as a safeguard: `ok` with `created` true while the worktree is on the branch, and `external_change` once the context was released or moved. A materialize whose pending row was abandoned answers as any abandoned request does, and the index is not told until `index refresh`. After it, `ticket show`, `ticket save` and `comment add` work on the item. In a registration with publication on, the next poll classifies the context as any other. |
| `agent add` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo` and `--input`; `--request-id` is accepted and common `--prepare` / `--confirm` answer `not_confirmable`. Commits exactly one file to the root's primary branch and publishes nothing (`repo sync` does); a repository that works by pull requests is refused with `pull_request_mode`. The data is `definition_write`. Writes `.manyhands/factory/agents/<name>.md`: input `name`, `harness`, `take` (an array of closed objects, one for each alternative, whose members are the conditions) and `body`; `model` and `may_set` optional. |
| `agent save` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo` and `--input`; `--request-id` is accepted and common `--prepare` / `--confirm` answer `not_confirmable`. Commits exactly one file to the root's primary branch and publishes nothing (`repo sync` does); a repository that works by pull requests is refused with `pull_request_mode`. The data is `definition_write`. Changes `.manyhands/factory/agents/<name>.md`: input `name` and `observation` (from `agent show`); `harness`, `model`, `may_set`, `take` and `body` optional, `null` clearing `model` or `may_set`. |
| `queue add` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo` and `--input`; `--request-id` is accepted and common `--prepare` / `--confirm` answer `not_confirmable`. Commits exactly one file to the root's primary branch and publishes nothing (`repo sync` does); a repository that works by pull requests is refused with `pull_request_mode`. The data is `definition_write`. Appends a `[[queue]]` table to `.manyhands/factory/workflow.toml`: input `name` and `owner`. |
| `queue save` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo` and `--input`; `--request-id` is accepted and common `--prepare` / `--confirm` answer `not_confirmable`. Commits exactly one file to the root's primary branch and publishes nothing (`repo sync` does); a repository that works by pull requests is refused with `pull_request_mode`. The data is `definition_write`. Changes the `owner` of one `[[queue]]` table of `.manyhands/factory/workflow.toml`: input `name` and `owner`. |
| `agent list` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo`; no `--input`, no mutation options. Reads the factory's definition set at the root's **local** primary branch (`refs/heads/<primary>`), from Git objects: it needs neither the primary checked out nor a clean working tree, and refuses in no mode (decision 10), a repository that works by pull requests included. The data is `agent_list`: each definition file with `path`, `digest`, `published` and `problems`; the workflow's `statuses`, `approval`, `reserved_statuses`, `reserved_fields`, `serves` (normalised), `queues` and `actions` (as `{status, action}` pairs) when it parses, null otherwise; each agent's `name`, `harness`, `model` and `valid`; the root's `governance` in the data directory in use, judged from the tips alone (no approvals), with `complete` and `unreadable`; and `covers`, the registrations the set governs or contests. `published` is true when the file's blob at the local primary equals its blob at the published primary (`refs/remotes/<publication remote>/<primary>`), false when it differs or is absent there, and null when the registration has publication off, no publication remote, or no tracking ref. A repository with no definition files answers `ok` with no workflow, no agents and its governance. Human output prints one record per line and escapes every value. |
| `agent show` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo` and `--name`; no `--input`. One agent of the set at the local primary, read as `agent list` reads. The data is `agent_show`: `name`, `harness`, `model`, `may_set`, `take` (each alternative as a closed object in the spelling of `agent add`'s input, a condition it does not state `null`, except that a `metadata` condition is `{key, value}` pairs whose values are shown as text, a number or a boolean the file holds read back as `"5"` or `"true"`), `body`, `digest`, `observation` (the digest's text, which `agent save` takes), `published`, `valid` and `problems`. An agent the set does not have is `path_not_found`. Human output escapes every value, and prints the body line by line, so no control character and no format character (Unicode category Cf, such as a tag character or a bidirectional control) reaches the terminal: each is printed as `\u{…}`. |
| `agent check` | Wave 07 Cycle 04 (vh-r0fxr). Required `--repo`; no `--input`. Every problem of the set at the local primary, read as `agent list` reads. The data is `agent_check`: `valid`, `problems` (each `{path, code, key}`, the `unmatched_url` problems of the root's own workflow included) and the root's `governance`. It answers `ok` whatever the set holds: whether the set is valid is in its data. |
| `queue list` | Wave 07 Cycle 04 (vh-r0fxr). Refuses `--repo`; no `--input`, no mutation options: it reads every repository registered in the data directory in use, at the local primary branches' tips, whatever is checked out (decision 10). The data is `queue_list`: each queue a governing workflow declares or an open ticket names, once and by name, with its `repositories` (those whose covering workflows declare it or that have open tickets in it, in the order of their roots), each with `root`, `owners` (the owner each covering workflow that declares the queue gives it, sorted: one when the repository is governed, several in a conflict, none when no covering workflow declares it), `declared` (`owners` not empty; false marks an undeclared queue there) and `open` (the count of tickets in the queue that are not closed, the closing ones included); and `unreadable`, each registration that could not be read with its `root` and `code`, while the others are still given. Human output prints one record per line and escapes every value. |
| `queue show` | Wave 07 Cycle 04 (vh-r0fxr). Refuses `--repo`; required `--name`; no `--input`. The open tickets of the queue from every repository registered in the data directory in use, as `queue list` reads them. The data is `queue_show`: `name`; `tickets` in ready order across the repositories (no priority last, then priority, then ID), each with `root`, `id`, `slug`, `title`, `status`, `readiness` (`ready` or `blocked`), `priority`, `assignee`, `worker` and `closing` (a ticket whose closure only another copy carries); `repositories` as `queue list` gives them for this queue (`root`, `owners`, `declared`, `open`); and `unreadable`. A `--name` that is no queue name (empty, or holding a control character) is `invalid_input`. Human output prints one record per line and escapes every value. |
| `factory approve` | Wave 07 Cycle 04 (vh-r0fxr). Refuses `--repo`; optional `--digest`; no `--input`, no mutation options. Unconfirmed, catalogued as a read as `request cancel` is, and keeps no request record: it is not a command of the mutation boundary. It reads the factory directory (`MANYHANDS_FACTORY_DIR`, else `manyhands-factory` under the platform's local data directory; empty is `invalid_path`, relative is joined to the working directory), and when `<factory directory>/data/manyhands.sqlite3` exists it opens a second service over `<factory directory>/data`, the factory's own data directory, whatever `MANYHANDS_DATA_DIR` says; otherwise there are no registrations and nothing is opened or created. The data is `factory_approve`: `factory_directory` (`path`, null when none could be determined, and `exists`), `waiting`, `unread` and `approved`. `waiting` has one entry for each `(source, path, digest)` of a definition file at a registration's published tip that differs from its approval or has none, each with `source`, `path`, `digest`, `approved_digest`, `change` (`added`, `changed` or `removed`), `diff` (unified, three lines of context, from the approved content, or from empty, to the tip's) and `roots`, the registrations whose sets hold it; an approved `workflow.toml` is listed as `removed` only when no readable registration of the URL holds it at its published tip (a clone that lacks it does not remove what another clone of the same URL still holds), with the removal's token as its `digest` (it can never equal a file's digest), the approved digest as `approved_digest` and a diff to empty. `unread` lists each registration whose published tip was not read, with `root`, `reason` (`no_published_primary`, `no_url`, `setup_pending` or `unreadable`) and `code` (the result code of an unreadable one, else null); an unread registration offers no removal of its source's approvals. The listing answers `ok` and creates nothing. With `--digest <d>`, a `d` that is not 64 lowercase hexadecimal characters is `invalid_input`, and a missing factory directory is `path_not_found`; otherwise every entry with digest `d` is approved in one transaction, each only if its stored row still is the one the listing was made against (a row changed meanwhile is `external_change` and approves nothing), and `approved` lists them. When no entry has `d` but a stored row holds it (an approval, or an approved removal's token) the answer is `already_applied`, so a retry after a poll moved the tip, or after a removal was approved, answers as the first run did; with neither, `invalid_input`. Human output prints each file on a line and its diff line by line, every value escaped. |
| `factory setup` | Wave 07 Cycle 06 (vh-eqzn3). Refuses `--repo`; optional `--key <path>`; no `--input`, no mutation options. Catalogued as an unlocking read as `host observe` is: it asks on the terminal device for consent at the host and the CI rule, even with `--json`, and only `--non-interactive` turns the prompts off (a consent that cannot be asked leaves the repository waiting: the host's answers `host_approval_required` and the CI rule's answers `confirmation_required`), and it keeps no request record. It answers `platform_unsupported` off Linux before anything else. It makes the factory directory and its folders, writes the `factory.toml` template when there is none, registers the shared key, checks each repository's clone and brings it into the factory's data directory. The data is `factory_setup`, the report of what setup did for the directory and for each repository: it is the data of every answer once setup has begun, a failure included (`invalid_configuration` after the template was written, `factory_running` for a held lock, `path_not_found` for a missing clone), with `stop` naming why setup went no further than the directory, the file, the lock or the key. Human output prints one line for each fact, as `factory status` does, and a failure with its report on standard error. |
| `factory run` | Wave 07 Cycle 06 (vh-eqzn3). Refuses `--repo`; optional `--dry-run`, `--once` and `--until-idle`, at most one; no `--input`. An unlocking read as `factory setup` is: it asks on the terminal device for a key's passphrase, even with `--json`, and only `--non-interactive` turns the prompts off. It answers `platform_unsupported` off Linux before anything else. `--once` and `--until-idle` run the dispatcher as a plain run does, with the same host and the same checks, and stop it as the library's loop stops for them: `--once` at the end of the tick at which one run of kind `run` that reached the host has ended, and `--until-idle` at the end of a tick when nothing is left to do, with the stop reasons `once` and `idle`. It runs the dispatcher in the foreground and writes one event per line on standard output, ending with its `stopped` event; an envelope is written only for an answer before `started`, whose data is `factory_run` (`code`, `path`, `reason` and the `problems` of `factory.toml`, as the human form says them; every such answer before the dispatcher starts carries it, except a usage error the parser gives, such as an unknown option, which carries none), in the order `platform_unsupported`, a usage error for more than one of the three options, `invalid_path` when no factory directory can be determined, `invalid_configuration` for `factory.toml`, `invalid_path` for the directory and its folders (a missing folder is refused, not made), then at the lock `factory_running` for a lock another holds and `invalid_path` for a lock path that is no regular file, then `factory_running` for a store that shows a dispatcher running, and last the code of a failing open of the factory's data directory; each creates nothing. The exit status is that of the code of the `stopped` event: `ok` for a stop request, an interrupt and a dry run, the key's code for a key stop, `invalid_path` for a lost lock, `internal_error` for a store or an output failure. |
| `factory stop` | Wave 07 Cycle 06 (vh-eqzn3). Refuses `--repo`; optional `--now`; no `--input`. Catalogued as a read, keeps no request record and creates nothing. The data is `factory_stop`: `running` and `requested` (`stop`, `stop_now` or null). When the factory's store shows a dispatcher running (a start, no stop and a live process) it writes one request, `stop` or with `--now` `stop_now`, and answers `ok`; with `--now` the dispatcher also asks each run in progress to end, with a grace of 60 seconds, before it stops; otherwise, with no factory directory or store included, it writes nothing and answers `already_applied`. Human output says which. |
| `factory status` | Wave 07 Cycle 06 (vh-eqzn3). Refuses `--repo`; optional `--watch`, which prints the status again each time it changes until it is interrupted, and `--id <ticket>`, which gives what the store holds of that ticket (`invalid_id` for a bad ID, `item_not_found` for a ticket the store does not hold); no `--input`. Catalogued as a read; it creates nothing and takes no lock. The data is `factory_status`: `directory`, `set_up`, `modes_ok`, `running`, `harnesses_judged_by` (`dispatcher` when a running dispatcher's recorded runnable set decided which agents are paused with `harness_unavailable`, `caller` when the status judged by its own `PATH`, null when none was judged), `stopped_cleanly`, `started_at`, `lock_held_elsewhere`, `lock_invalid`, the `problems` of `factory.toml`, its `repositories` (`name`, `url`, `state`, `skip`, `last_poll`), the registrations it does not list as `others`, its `workers` (`name`, `agent`, `holds`, `would_take`, `idle`), the `paused` agents and the `told` notices. It answers `ok` whatever `factory.toml` holds (its problems are data), and with no factory directory `set_up` is false and every list empty. Human output writes one line for each fact, as the dispatcher's events are written, with each text quoted and its controls and hiding characters escaped.
| `factory check` | Wave 07 Cycle 07 (vh-pwd36). Refuses `--repo`; no options and no `--input`. Catalogued as a read, delivered by `C5` as the factory's other verbs are; it needs no `factory setup`, creates nothing under the factory directory and keeps no request record. It starts a scratch worker's sandboxes on this machine, in a temporary folder of the system's that is removed after, and answers `ok` whatever it finds. The data is `factory_check`: `ready` (every check is `ok`) and `checks`, each with a `name`, a `state` (`ok`, `failed`, `missing` or `skipped`) and a `reason` in plain words that names no path of the operator's. The checks, in order: `bwrap`, `pasta`, `ip` (`missing` when not found), `nix_daemon` (`failed` when `nix_daemon = true` and the Nix daemon reports the operator trusted or does not say), `sandbox_paths` (each configured entry exists and none is refused), `sandbox`, `network`, and the probes run inside the harness's sandbox shape, `home`, `keys`, `agent`, `variables`, `sockets`, `keyring`, `terminal`, `loopback`, `inbound`, `link_local` and `nix_store`; a check is `skipped` when one it needs did not pass. It answers `platform_unsupported` off Linux, `invalid_path` when no factory directory or no home folder of the operator can be determined and `invalid_configuration` for a `factory.toml` problem other than a missing file (which means the defaults), each with `factory_run`'s data. Human output writes one line for each check. |
| `factory clear` | Wave 07 Cycle 06c (vh-0z35y; K-10). Refuses `--repo`; required `--id <ticket>`, a canonical ULID (`invalid_id` otherwise); no `--input`, no mutation options. Catalogued as a read: it takes no lock, reads no key and keeps no request record of the mutation boundary, and it writes only one row to the factory's store, a clear request that the running dispatcher carries out at a later tick (decision 2); it never clears anything itself. It finds the ticket across every repository the store holds, listed in `factory.toml` or not (a ticket the store records only by its comments counts as held, and has nothing to clear). The data is `factory_clear`: the `ticket`; its `repositories`, each with its `repository` (the URL as the store keeps it) and its `clears`, each `{part, run}` with `part` one of `flag`, `park`, `stuck` and `run` in that order and `run` the run the part belongs to; the `request` (the request's ID, an integer, or null when none was written); and `dispatcher_running`, by the store's record and its process. For a repository `factory.toml` lists it lists the ticket's flag, park and stuck mark, and a run waiting at `returned` whose pack out keeps failing and which owes no write; for one it no longer lists, its marks and every unended run that owes no unpaid write. A clear migrates the store as `factory run` does (R-36). With no factory directory possible it answers `invalid_path`; with no directory or store, or a ticket the store does not hold, `item_not_found`; with nothing to clear, `already_applied` with the repositories it found, an empty list of clears for each and no request; with a store or configuration that cannot be read or written, `internal_error`; otherwise `ok`. A `--repo` or a missing `--id` is refused as `usage_error` before the verb is reached. Human output writes one line for the request and one for each part, as `factory status` does, and a note when no dispatcher is running. |
| `factory abandon-close` | Amended 2026-12-28 by vh-2twr9, after the owner's decision of 2026-12-27 that a new factory verb, not `operation abandon`, ends a stopped factory close. Refuses `--repo`; required `--id <ticket>`, a canonical ULID (`invalid_id` otherwise); optional flag `--confirm` (no value, as `skills install`'s); no `--input`, no `--prepare`. Catalogued as a read, delivered by `C5`: without `--confirm` it makes every check and writes nothing. It ends the closure operation that a close the dispatcher stopped after its checkpoint left unfinished in the factory's registry (`<factory>/data`), which `operation abandon` refuses and `operation resume` finishes only as a person's close, merging the primary as it now stands with no approval check. It reads the stopped close from the store: the ticket's newest run whose close result is `close_stopped`, or `closed` or `closed_elsewhere` with a cleanup still pending (the shape of a close that published its primary and stopped at its cleanup; a `closed` run with no cleanup is done), with the tips its owed close carries. In one transaction under the clone's repository lease it ends the record as a refused closure ends (`abandoned`, with the external change it stores) and its own reservation row `cancelled`, then puts the clone's ticket branch back to the tips' context when it stands at the checkpoint the close wrote, and the clone's primary back to the tips' published primary when it stands at the merge the close made, by the checkpoint's safe checkout and a guarded ref move; a primary that stands at a published commit (the tracking primary or one behind it) is left. It deletes no commit, branch or worktree, publishes nothing, contacts no remote and writes no ticket: the clone's ticket stays at the status the close was sent at, which no worker takes when no agent's `take` names that status, and a person sets `merge_approved` on the published branch to have it approved again. It then withdraws the stopped close's `close:` notice, so the next close of the ticket, being another run, tells its own. It takes the dispatcher's machine-wide lock for its whole run and answers `factory_running` when it is held or the store shows a dispatcher running. The data is `factory_abandon_close`: the `ticket`; the `repository` (the URL as the store keeps it), the `run` whose close stopped and the `operation_id` and `step` of the operation, each null when none was found; `context_reset` and `primary_reset`; and `applied`, false for a preview. With no factory directory possible it answers `invalid_path`; with no directory, store or registry, or a ticket the store does not hold, `item_not_found`; with no stopped close, or none whose operation is unfinished, or one whose closure reached the published primary, `already_applied` with `applied` false and the rest null or false; with a ref that stands where the close did not put it or a worktree with uncommitted changes where a ref must move, `external_change`, with nothing changed; with a live process under the operation, `busy`; with a store, configuration or registry that cannot be read or written, `internal_error`; otherwise `ok`. A `--repo` or a missing `--id` is refused as `usage_error` before the verb is reached. Human output writes one line and a note saying whether anything changed. The `operation abandon` row above is unchanged: it still refuses a closure operation. Amended 2026-12-29 by vh-2twr9 (owner decision, option 1 of the cleanup-only stop): a close stopped only at its cleanup, its primary published (step `published`, cleanup pending `remote_context_changed`: a person pushed to the ticket's published branch while the close ran) is the one exception, and only when the primary child's own record proves the publication (it completed with its authority). It holds nothing: the cleanup keeps no reservation, so `poll once` and writes on other tickets go on, and a new request does not replace its record (it answers `recovery_required` and writes no closure record). The verb ends only the record, exactly as above, and puts nothing back: the clone's refs, the ticket's local branch and worktree, the published branch and the person's commit stay, and `merge_approved` is not needed again, since the ticket is closed on the published primary. Its answer (`cleanup_only` true) names, as `kept_commits` (`oid`, `summary`; at most 20, newest first), the commits on the published ticket branch, as the clone last saw it, that the primary does not hold, most likely a comment added while the close ran. Nothing deletes them: a person files a new ticket for what they say or merges the branch into main by hand. `context retire` refuses the leftover local branch and worktree (`external_change`) while the published branch holds a commit the clone's branch lacks, so they stay until a person removes them in the factory's clone; a test pins both. Any other cleanup stop (`context_changed`, `ignored_files`, a remote deletion failure) is still `already_applied`, left for `operation resume`.
| `factory login` | Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-7 and the design's Part E). Refuses `--repo`; required `--harness <name>`, a built-in's name or a `[harness.<name>]` table that has a login; no `--input`, no mutation options. Catalogued as an unlocking read, delivered by `C5` as the factory's other verbs are, and it prompts (the terminal device is opened even with `--json`; `--non-interactive` turns it off). It signs the harness in at the operator's terminal, in a login sandbox (the harness's isolation and network, an empty temporary home, no worker folders, `TERM` passed, the terminal device as its standard input, output and error) and keeps what the sign-in leaves under `<factory directory>/logins/<harness>/`: a token login's token, which the operator pastes with echo off after the sign-in, at a prompt that names the long-lived token the harness's login command printed and not the code of the sign-in page (surrounding white space, a leading `[200~` and a trailing `[201~`, and white space again, removed, then 20 to 4,096 characters, each a letter, a digit, `-`, `_` or `.`, else `unlock_failed` at once, without asking again, with a reason that says it is not a token); a shared login's files; an imported login's export. Each is a new private file renamed over the kept name; a shared login's folder is repaired first and its lock waited for (at most 10 seconds) and then held while it is renamed. The terminal's mode is saved before and restored on every path, and after the sign-in the modes of bracketed paste, the alternate screen and mouse reporting are reset and the cursor shown. The data is `factory_login`: `harness`, `kind` (`token`, `shared` or `imported`) and `kept`. The answers, in order: `platform_unsupported` off Linux; `invalid_configuration` for a `factory.toml` problem other than a missing file (which means the defaults) and `invalid_path` for a factory directory that is a link, is not a folder or is open to others, each with `factory_run`'s data; `usage_error` for an unknown harness or one with no login, with no data; `sandbox_unavailable` with `factory_login` data (`kept` false) when the sandbox's tools are missing, its reason naming the tool that was not found; `usage_error` again for no terminal (also with `--non-interactive`), with no data; then the factory directory, `logins/` and `logins/<harness>/` are made when missing, so that the operator may sign in before `factory setup`; `busy` when another sign-in of the harness is in progress or a Codex run may hold the shared login (a lock not had in time, or a rename that fails; a rename that fails for a token or imported login is `busy` with a reason that names no Codex run), with no data; `cancelled` (an interrupt, the end of input or an empty token; the first interrupt asks the sign-in to end and a second ends it at once, and a termination, a hang-up or a quit ends it at once) and `unlock_failed` (a sign-in program that exits non-zero, a sign-in that cannot be started, a `logins/` folder that is a link or open to others, a login that cannot be kept, a malformed token), each with `factory_login` data, `kept` false and nothing kept; otherwise `ok` with `kept` true. A token or imported login takes effect at the next run; a running worker reads a new shared login at its next read. Human output writes one line on success, and on failure the headline "The sign-in did not finish." for `unlock_failed` and for `busy` "A sign-in of this harness is in progress, or a run of this harness holds its login." for a shared login and "A sign-in of this harness is in progress, or its login could not be kept." for a token or imported login, in place of the registry's messages, which `--json` keeps. |
| `factory follow` | Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-10 and the design's Part G). Refuses `--repo`; optional `--worker <name>`; no `--input`, no mutation options. Catalogued as a read, delivered by `C5` as the factory's other verbs are; it takes no lock, creates nothing and writes nothing. It follows a run of kind `run` (never a `release` or a `clear` run) of the factory's store: with `--worker`, that worker's run in progress or, failing that, its latest; without, the run in progress that began last or, failing that, the latest. It prints the run's log from the start and then what is added, once a second, until the run has ended and its log is read to the end, or until no dispatcher is running and the log has not grown for 10 seconds (the last envelope then says `ended` is false); Ctrl-C ends it with `ok`. A log that does not exist yet is waited for; a log that is a link, a folder or another file that is not a regular file is not read and answers `invalid_path`. It runs on every platform. Claude's stream-json lines (objects whose `type` is `assistant`, `user`, `system`, `rate_limit_event` or `result`) are shown as readable lines, each a turn's text, a tool's name (`tool: <name>`), a rate-limit event's status (`rate limit: <status>`, nothing else of the event) or the result (`result: <subtype>` and its text), each further line of a decoded string indented by two spaces; every other line is shown as it is. Every line printed in human output, decoded or not, is first split at `\n` and then cleared of the characters of Unicode's general categories Cc (but tab), Cf, Zl and Zp, so that `\r`, U+0085, U+2028 and U+2029 are removed and not split at (`50%\r60%` shows as `50%60%`). The data is `factory_follow`: `run` (the run's number, or null), `worker` (or null), `text` and `ended`. With `--json` each new part of the log is one envelope whose `text` is the log's bytes decoded as UTF-8 with invalid bytes replaced, not cleared, with `ended` false; when the run ends, a last envelope with an empty `text` and `ended` true; when the follow gives up on a run that had not ended, a last one with an empty `text` and `ended` false. With no factory store, or no run to follow, the answer is `ok` with one envelope of `run` null, `worker` null, an empty `text` and `ended` true. A `--worker` that `factory.toml` does not name is `usage_error`; with `--worker`, a `factory.toml` that cannot be read, `invalid_configuration` (without it the file is not read); no factory directory possible, `invalid_path`; a store or log that cannot be read or output that cannot be written, `internal_error`. Human output writes the lines on standard output and the notes on standard error. |
| `factory resume` | Ticket vh-ra8h5. Refuses `--repo`; required `--harness <name>`; no `--input`, no mutation options. Catalogued as a read, delivered by `C5`; it takes no lock, reads no key and writes only the lifting of the harness's pause (see the amendment of 2026-12-28 in the catalog's counts). The data is `factory_resume`: `harness` and `lifted`. Its codes are `ok`, `already_applied`, `usage_error`, `invalid_path` and `internal_error`. |
| `skills list` | vh-0vtgn. Refuses `--repo`; optional `--source <dir>`; no `--input`, no mutation options. Catalogued as a read, delivered by `C5` as the factory's verbs are; it keeps no request record and writes nothing. Lists the published skills (each directory under the source that holds a `SKILL.md`) and the files of each. The source is `--source`, else `skills/` next to the executable (a release archive), `../Resources/skills` of it (the macOS app), or `skills/` of the invocation directory or the nearest directory above it (a checkout); none of them there is `path_not_found`. The data is `skills`. |
| `skills install` | vh-0vtgn. Refuses `--repo`; optional `--source`; exactly one of `--dest <dir>` or `--target claude\|agents` (neither or both is `invalid_input`), with `--scope project\|user` (default `project`) only with `--target`; optional `--confirm` (a flag here, not the ULID of the mutation boundary); no `--input`. Catalogued as a read that keeps no request record. `--target claude` is `.claude/skills` and `--target agents` is `.agents/skills`, under the invocation directory for `project` and the home directory for `user`. It copies the whole set, never links, and replaces each skill directory that is missing or differs whole, so a file the source no longer has goes with the old copy; a directory whose name the source does not hold is left alone. Without `--confirm` it writes nothing and shows each skill's state; with it, it writes and answers `ok`, or `already_applied` when every skill was current. The data is `skills`: `state` is the state before the copy and `applied` says whether it wrote. |
| `skills check` | vh-0vtgn. Refuses `--repo`; the options of `skills install` but `--confirm`; no `--input`. Catalogued as a read that writes nothing. Compares each skill of the source with the destination's copy (`missing`, `current` or `differs`, by file list and bytes). Like `factory check` it answers `ok` whatever it finds, and a script reads `current`. The data is `skills`. |
| `context cleanup` | Wave 06 Cycle 05 (vh-ssepw). Retires the context of an item whose work reached the primary some other way (a merge on the forge, a squash, a branch kept after the merge) and, when the publication remote still holds the item's branch, deletes it there. Confirmed, `--repo`, `--id`, `--request-id`, `--prepare` and `--confirm` as `ticket close`; no `--kind`, `--input` or force: the item's kind is the library's to find (an unfinished record of the item, else the index's item, else its local branch), and an ID that is no item is `item_not_found` with nothing recorded. It works the same in either mode, and answers `setup_pending` for any pending setup, first-time or a change, as close and promote do. The prepare reads local state only. An unfinished lifecycle record of the item, a cleanup's included, holds it off: `recovery_required` naming its holder, the request that holds it or the `operation resume` that continues it. It is blocked, with every blocker in `data.blockers` in the lifecycle's order and the new blocker `not_done_on_primary` appended (`lifecycle_blocked`): `context_missing` (an item with no active context), `context_nonconforming`, `context_dirty`, `context_conflicted`, `conflict_pending`, `local_operation_pending`, `comment_publication_pending`, `primary_missing`, `primary_not_checked_out`, `primary_dirty`, `primary_conflicted` (the root must be on a clean primary), `context_behind_remote` (the remote-tracking tip is ahead of the context or beside it while the last fetch saw the branch present: `item sync` or a poll brings its commits in first, and a branch observed deleted is never behind), `history_unknown` (no observed tip of a branch that may be on the remote) and `not_done_on_primary` (a ticket whose local primary copy has no closure or is absent, or a document the local primary holds no copy of, by its ID). A proof that cannot be decided (a shallow repository, missing objects, unrelated histories, several merge bases, an invalid primary copy) is `recovery_required`, recorded nowhere. Otherwise the preview's data is tagged `context_cleanup_preview` (schema `context_cleanup_preview.schema.json`): the item, its kind, its slug, the branch, the primary branch, the remote (null with none), `context_oid` (`L`), `remote_context_oid` (`R`, the remote-tracking ref's value whenever the ref exists, a stale one of a deleted branch included; null with none), `primary_oid` and `unheld`, empty when the primary holds all the branch holds (a merge, or a squash that folds it) and otherwise each path the branch holds that the primary does not; when the remote's branch was observed deleted at an `R` other than `L`, it also lists the paths `R` holds that the primary does not, joined by path with `L`'s, even when `L`'s own proof passes, and a proof of `R` alone that cannot be decided is `recovery_required`; human output prints `not on <primary>: <change> <path>` for each. Its effects are `remote_branch_deleted` (when `R` is set), `worktree_removed` and `branch_deleted`. The consent digest binds the item, its kind, `L`, `R`, the `unheld` list, the remote's name and its endpoints and the primary branch, not the primary's commit. A confirm that differs from it is `external_change` with nothing recorded or deleted, and a run that finds its record at `confirmed` meets the same difference and ends the record refused (`abandoned`, `external_change`) with nothing deleted. With no publication remote a confirm has no connection and no reservation: it removes the worktree and deletes the branch at `L` by compare-and-swap, records the context retired at `L` with the stored outcome `none`, and answers `ok` with the data `context_cleanup` (`context_cleanup_mutation.schema.json`: the item, its kind, the operation, `remote_branch` `deleted`, `absent` or `none`, `pending` and `configuration`), human output `remote branch: <state>` and `context: retired`. A removal that stops (the branch moved, the worktree unclean or locked, a nested repository, a partial prune) is `recovery_required` with the record left at its step, and the same request goes on once the cause is gone; a publication remote or primary branch that changed since the cleanup began (`pending` `configuration_changed`, with `configuration` naming what it began with) is `recovery_required` until it is restored, and `request cancel` and Ctrl-C answer `cancelled`, exit 130, with the record left for the same request. A finished request replays its stored answer, a refused one answers `external_change` again with nothing done, and `operation list` and `operation resume` carry an unfinished cleanup as a `close` or `promote` of its item whose attribution names `context cleanup`. Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): **The remote path.** With a publication remote a confirm that finds its record at `confirmed` re-checks consent, takes the item's remote reservation (the reservation of the kind's lifecycle, an operation `close` or `promote`), connects with the selected key, checks the branch's head and the worktree against `L`, saves the step `remote_deleting`, and deletes the remote branch only if the fresh advertisement still shows it at `R`, observing the result on a fresh connection. `remote_branch` in the answer is `deleted` when it deleted the branch, `absent` when the fresh advertisement no longer showed it (the forge deleted it since, or the tracking ref was stale), and `none` when there was nothing to delete: no publication remote, or no tracking tip (a publication remote is still asked, under the reservation, whether the branch is advertised, and an advertised branch is refused below). A branch advertised at another tip before the delete, or seen at another tip after it, is not deleted by this cleanup, or not left deleted: the record ends refused (`external_change`), its reservation ended, the context is kept, and a poll and a new prepare follow. A delete not seen (the branch still at `R` after it) is `push_rejected`, with the record left at `remote_deleting` and its reservation kept, and the same request observes again and tries again; a branch that the forge recreated at the same tip reads so too until the cleanup is abandoned. A record found at `remote_deleting` again, after a stop, a cancellation between the save and the send, or a lost process, re-runs with no consent re-check and observes: a branch no longer advertised is `deleted`, also when the forge deleted it first. A process lost after the delete was observed (`remote_deleted` or later) is finished by the same request with no connection. Ignored files in the worktree go with it, as a direct close's do. **The data.** The `context_cleanup` data carries `item_id`, `kind`, `operation_id` and `remote_branch` (`deleted`, `absent` or `none`, null until the record stores its outcome), and two fields that say why a record is unfinished: `pending` (`cancelled`, `recovery_required`, `configuration_changed`, `busy` or `poll_yielding`, null exactly when the cleanup finished) and `configuration` (`{remote, primary_branch}`, set exactly when `pending` is `configuration_changed`). A `busy` answer that names the operation holding the reservation has that blocker as its whole data, as every verb's busy answer does (`item sync`'s included), so `pending` `busy` shows only when no holder can be named. Human output prints `remote branch: <state>` and `context: retired` on success. **Stops.** A refusal before the delete (the context, the consent, the head check or the full check differs) ends the record and its reservation together, `external_change`, with nothing deleted. `busy` and `poll_yielding` at the reservation answer as `item sync` answers them, with nothing held, and the same request continues. A transport, key or host stop after the reservation answers as `item sync` answers that stop (with its host data), keeps the reservation held, and the same request continues once the cause is gone; the cleanup can be abandoned. A configuration fence (a key selection or clearing, a changed endpoint, or a poll that finds the configuration unreadable moves every held reservation to `interrupted`) answers `recovery_required`: before the delete was observed it offers `repo.inspect` and then `operation.abandon` of the operation, and at `remote_deleted` or later the same request finishes the local retirement with no connection and ends the fenced row as a supersession ends one. After the delete was observed, or once a cleanup with no publication remote began its local removal, a changed publication remote or primary branch stops the local completion with `pending` `configuration_changed` and `configuration` naming what the cleanup began with, until it is restored, when the same request finishes it, and abandon is refused there. A local removal that stops after the delete (the branch moved, the worktree unclean or locked, a nested repository, a partial prune) is `recovery_required` with the record and its reservation kept, and cannot be abandoned. **Holds.** While a cleanup holds its reservation every local write of the repository (a comment's included) and `index refresh` answer `recovery_required` naming it, and `poll once`, `item sync` and `repo sync` answer `busy`, so no synchronization publishes the branch again and no poll materializes it again, until it finishes, is abandoned, or a configuration fence interrupts its row (these holds lapse then; the next two do not). An unfinished cleanup record of the item, at any step and in either mode, holds every lifecycle prepare of that item (`recovery_required` naming the holder: a new request's `close`, `withdraw-closure` or `promote`, or another cleanup) and every retirement of it (a poll's `--retire-completed` skips it, `context retire` and the desktop's retirement are refused naming the holder). `remote select` and `remote remove` are refused while the reservation is held and a pull-request setup change is refused while any cleanup is unfinished; once the remote is changed, the cleanup's next run ends refused or meets a fence. **Cancellation and abandon.** `request cancel` and Ctrl-C are honoured at the run's next safe point (before the delete is sent, after it is sent (before or after it is observed), or before a step of the local removal), where the answer is `cancelled` (exit 130), the record stays at its step and the same request continues from there. A cancellation the run reaches no safe point with is not honoured: a delete that stops for another cause answers its own stop (`push_rejected`, or the transport's code), and one that arrives after the last step's check lets the cleanup finish (`ok`, or `discovery_pending`, exit 4, when its index step is owed). A cancellation honoured after the delete is sent leaves the record at `remote_deleting` with `remote_branch` null, because the outcome is stored after that safe point: null means the record is at `confirmed` (nothing deleted) or at `remote_deleting` (the branch may already be deleted, and the same request observes it), and set means the outcome is stored, `none` included when there was no remote branch. `operation abandon` reaches an unfinished cleanup until its delete was observed (see its row). A request sent again after it was abandoned answers `external_change`, and a run that finds its record terminal once it holds a reservation ends its own reservation, deletes nothing and answers `external_change`. A new prepare for the retired item answers `blocked` with `context_missing`. Cleanup of a surviving remote *setup* branch (`manyhands/setup/<id>`) is not included: it is left on the remote for the person to delete. |
| `context sync-local` | Required `--id`, `--input` with `observation` from `context observe-local`. Unconfirmed. Brings committed local primary into the item's context through the closure-recovery gate's operation: no network, no primary change, no implicit context, frozen parents. A conflict stops `recovery_required` and names its operation, which `context show-local` and `context resolve-local` take. Amended 2026-11-03 by C5 (decision 3). |
| `context show-local` | Required `--operation-id`, optional `--token`. Read a local-context synchronization: state, next step, observation and each conflicted path's token. With `--token` and `--json` only, return that path's `base`, `local`, `incoming` and `historical` (R-15); human mode refuses `--token` as a usage error. A remote synchronization's ID is `invalid_input`, naming `conflict show`. No mutation options. Amended 2026-11-03 by C5 (decision 3). |
| `context resolve-local` | Required `--operation-id`, `--input` with `observation` and `resolutions`, one `{token, source}` per conflicted path, from `context show-local`. Unconfirmed. Writes complete sources against issued tokens and finishes the synchronization under the same request; a partial accepted resolution is finished by resending its original request with the same sources. An external-only conflict is refused before anything is written. Amended 2026-11-03 by C5 (decision 3, decision 30). |
| `id new` | Generate and return a canonical ULID for caller-owned requests/items/comments; no repository mutation. |

The C5 `poll once` row's no-cleanup rule describes the default mode. The only
exception is the explicit `--retire-completed` mode specified below; neither
background polling nor an ordinary invocation inherits that consent.

Amended 2026-11-09 by Wave 03 D6 (decision 16): this governs the CLI. The
desktop, by the owner's decision, follows each completed poll with one ordinary
`context retire` per reported completed item; that changes neither the CLI's
`poll once`, its flag, nor the consent of any CLI invocation, including the
`context retire` row above and "Execution is the new deliberate consent"
below.

Amended 2026-12-10 by Wave 07 Cycle 06c (vh-0z35y; the Cycle document's K-10 to K-12 and K-14, and the Cycle's design D-2): four rows of the taxonomy above were rewritten or added by this Cycle, and each says what the code does. `factory clear` is a new row, and its verb takes the catalog from 99 to 100 verbs, and to 101 with Cycle 07's `factory check` (the amendments of this date to the counts above). The row of `factory run` says that `--once` and `--until-idle` answer `command_unavailable` with "arrives with Cycle 07, which gives the factory its worker host", where Cycle 06's said Cycle 06b, because the library's loop now stops for them and Cycle 07 makes them available (the amendment of this date under "Exit statuses and partial completion"). Amended 2026-12-11 by the merge of Wave 07 Cycles 06c and 07: Cycle 07's host is on main, so `--once` and `--until-idle` no longer answer `command_unavailable`; the row of `factory run` says what they do. The row of `factory stop` says that `--now` also asks each run in progress to end, with a grace of 60 seconds, before the dispatcher stops, where it said that `--now` stops as `stop` does. The row of `factory status` says that `--watch` and `--id` work, where they answered `command_unavailable`. The data of `factory_status` that the row lists is the data of Cycle 06, and this Cycle adds to it: `runs` (each unended run, with `run`, `repository`, `ticket`, `worker`, `agent`, `kind`, `step`, `began_at`, `elapsed_seconds`, `counted_runs` and `last_result`), `tickets` (each ticket the store marks flagged, parked or stuck, with its `repository` and `ticket`, its `flagged`, `parked` and `stuck` marks, each `{run, reason}` or null, `counted_runs` and `last_result`), `backoffs` (`worker`, `reason` and `until`), `clears` (each clear request not finished: `request`, `ticket` and `requested_at`) and `ticket`, the detail that `--id` asks for, null without it (the `repositories` that hold the ticket, its `holder`, `flag`, `park`, `stuck`, `counts` and `runs`, newest first and at most 50, each with `run`, `kind`, `agent`, `worker`, `step`, `ended`, `outcome`, `action`, `result`, `reason`, `began_at` and `ended_at`); each of `repositories` gains `clone_change`, the code of the change for a clone that fails a check, and each of `told` gains the `recipient` it was told to besides its `subject` and `reason`. `--watch` reads the status again every second and prints it each time it changed, apart from its elapsed seconds, until Ctrl-C, which ends it with `ok`; a reading that is not `ok` is printed and ends it with its code, and with `--json` each print is one envelope on one line. `--id` answers `invalid_id` for an ID that is not canonical and `item_not_found` for a ticket the store holds nothing of, a missing directory or store included. The status, `--id` and `--watch` take no lock and write nothing. `factory setup`'s row changes as the carried findings of Cycle 06 asked: setup checks the host of a repository that is already set up as it does a new one's. A host pinned to the key it presents asks nothing, an unpinned host asks for consent and is pinned as `host approve` pins it (`host_approval_required` when the consent is refused or cannot be asked), and a host that presents another key is refused with `host_replacement_required`, whose reason is one line that names the command that replaces the pin in the factory's data, `MANYHANDS_DATA_DIR=<factory>/data manyhands-cli host replace --repo <clone> --input <file>`; setup never replaces a pin itself. A repository already set up with no key selected now answers `no_selected_key`, as a new one does. Before it sends again a poll that an earlier setup left recorded, setup checks whether the person pressed Ctrl-C, and when so it stops with `cancelled` and keeps the poll's row for the next run.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-8, K-10 and K-11, and the Cycle's design D-4): the rows of `factory login` and `factory follow` above are new, and the row of `factory check` changes in two places. **`factory check`'s checks.** The row's list ends at `nix_store`, and now continues, for each harness in the order of `factory.toml` (the built-ins `claude`, `codex` and `opencode` first, then the custom tables in the file's order), with `harness:<name>` and then, for a harness with a login, `login:<name>`: with the built-ins alone, `harness:claude`, `login:claude`, `harness:codex`, `login:codex`, `harness:opencode` and `login:opencode` follow `nix_store`, and a custom harness with no login adds `harness:<name>` only. The check's `name` is a string and has no enumeration. `harness:<name>` is `missing` when the program is not found, `skipped` when a sandbox check did not pass, `failed` when a `home_sources` entry is refused or `<program> --version` does not exit 0 within 10 seconds in a scratch harness sandbox, and `ok` otherwise; `login:<name>` is `missing` when no file of the login is kept, `failed` when the login is not sound (a kept file that is not a regular file, a login the host's own reading of it refuses, a lock that is not a regular file, or a token more than 365 days old by its file's modification time), and `ok` otherwise, its `reason` giving the login's age in days. **`ready`.** The row's `ready` ("every check is `ok`") is now true when every sandbox check is `ok` and at least one harness has every one of its own checks `ok`, as the schema's description says; the start check of `factory run` is still the sandbox's checks alone, so a missing login stops no `factory run` at its start: it pauses that harness's agents. Human output still writes one line for each check, with its name padded to 20 columns. The golden `tests/fixtures/cli_v1/factory_check.json` shows the 18 sandbox checks and those six, none of them `ok`. **The new verbs' data.** The two verbs add the data roots `factory_login` (`harness`, `kind` (`token`, `shared` or `imported`) and `kept`) and `factory_follow` (`run`, `worker`, `text` and `ended`), each with a schema under `schemas/v1` and a golden (`tests/fixtures/cli_v1/factory_login.json` and `factory_follow.json`); with them the data roots are 96 (`tests/mutation_contract.rs`'s `DATA_ROOTS`), as the verbs are 103, and `tests/cli/inventory.rs` pins the taxonomy rows against the catalog.

Amended 2026-12-12 by Wave 07 Cycle 08 (vh-pv168; the Cycle document's K-3 to K-6, departures 4 and 6 and decisions 6, 8 and 9, and the Cycle's design D-4): the row of `factory check` above changes in three places, and no verb, option, data root or result code joins the catalog, so the counts above stand. **`factory check`'s checks.** The list continues past the harness and login checks with `key` and then one `definitions:<name>` for each `[[repository]]` of `factory.toml`, in its order: with the built-ins alone and no repository, `key` follows `login:opencode` and there are 25 checks, and the golden `tests/fixtures/cli_v1/factory_check.json` now shows the 18 sandbox checks, the six harness and login checks and `key` (`skipped`: the factory is not set up), 25 in all and none of them `ok`, where the amendment above counts the 18 and the six. `key` is `missing` when no key is selected, `failed` when the selected key's file is not a file now, when the factory's records could not be read or when the publication host of a repository that the survey does not skip cannot be read, has no pin or has had its approvals reset, and `ok` otherwise, its reason saying whether the key has no passphrase, ssh-agent holds it or `factory run` will ask for its passphrase once (that case is `ok`). `definitions:<name>` is `missing` when the repository's clone is missing, `failed` when it is skipped for another reason, when the factory's records could not be read or when no agent serves it, and `ok` when at least one agent does, its reason naming them. Both are read from local state, with no network and no lock, and their reasons name no path and no key's fingerprint. The states widen: `skipped` is also "the factory is not set up", and `missing` is also "no key is selected" and "the repository's clone is missing"; the check's `name` is still a string with no enumeration. **Before and after setup.** The row's "needs no `factory setup`, creates nothing under the factory directory" holds before setup, when `<factory>/data/manyhands.sqlite3` or `<factory>/store.sqlite3` is absent and `key` and every `definitions:<name>` are `skipped`. Once both exist, the check opens the factory's own registry and store as `factory status` does, which migrates and audits a registry that an older build wrote, writing no record of its own, taking no lock and keeping no request record; if it cannot open them, those rows are `failed`. **`ready`.** The amendment above's `ready` (every sandbox check `ok` and at least one harness with every one of its own checks `ok`) now also needs, once the factory is set up, `key` `ok` and at least one `definitions:<name>` `ok`; before setup the new rows, all `skipped`, do not count. The start check of `factory run` is unchanged and never sees the new rows. The schema `schemas/v1/factory_check.schema.json` says all this in its descriptions and its shape does not change.

Amended 2026-12-15 by vh-0vtgn: `skills list`, `skills install` and `skills check` are new, catalogued as reads that refuse `--repo`, take no input and are not mutating, and delivered by `C5`; with them the catalog has **106 verbs, 52 mutating**, with **28 input-taking** verbs, the help golden lists 106 verbs, and the data roots are 97 (`skills`, one schema for the three verbs). `skills install` writes the filesystem outside any repository, so it shows its change and writes only with `--confirm`, a flag; it keeps no request record and no confirmation of the mutation boundary. No result code joins the registry.

Amended 2026-12-28 by vh-2twr9: one verb is new, `factory abandon-close` (its row in the factory table above), catalogued as a read that is not mutating, takes no input and carries one flag, `--confirm`, delivered by `C5` as the factory's other verbs are. The merged catalog has **107 verbs, 52 mutating**, with **28 input-taking** verbs, and the help golden `tests/fixtures/cli_v1/help_root.json` lists 107 verbs. No result code, blocker or recovery action joins the registry, and `operation abandon` is unchanged: a factory close's operation is ended by this verb alone.

Amended 2026-12-28 by ticket vh-ra8h5 (`01MAQ890A7ZFTC6DTD80T9N9CJ`): `factory resume` is new, catalogued as a read that refuses `--repo`, takes no input and is not mutating, and delivered by `C5`; with it the catalog has **107 verbs, 52 mutating**, with **28 input-taking** verbs, the help golden lists 107 verbs, and the data roots are 100. It takes the required option `--harness <name>`, takes no lock and reads no key, and writes one row to the factory's store, the lifting of a harness's pause for a refused login: it removes that pause and the notice told for it, so that a later refusal is told again. It answers `ok` with `lifted` true when it lifted one, and `already_applied` with `lifted` false when the harness was not paused or the factory has no store (it creates none); `invalid_path` with no factory directory possible, `usage_error` for a missing `--harness`, and `internal_error` when the store cannot be written. The data is `factory_resume`: `harness` and `lifted`. It runs on every platform. `factory login` also lifts the pause of the harness it signed in, once it has kept the login. No result code joins the registry.

Amended 2026-12-29 by the merge of the primary into vh-2twr9 (`01M9GN6FHPJM8SAGQN6RN7WCYN`): with both `factory abandon-close` and `factory resume` above, each a read that takes no input, the catalog has **108 verbs, 52 mutating**, with **28 input-taking** verbs, the help golden lists 108 verbs, and the data roots are 101.

Amended 2026-12-29 by the merge of the primary into vh-kx76k (`01M4H33R34Z7C7EEKTY1ZCT950`): with both `conflict abandon` (mutating, refusing `--input`) and `factory resume` above, the catalog has **108 verbs, 53 mutating**, with **28 input-taking** verbs, the help golden lists 108 verbs, and the data roots are 101.

Amended 2026-12-29 by the merge of the primary into vh-2twr9 (`01M9GN6FHPJM8SAGQN6RN7WCYN`) after vh-kx76k closed: with `factory abandon-close`, `conflict abandon` and `factory resume` above, the catalog has **109 verbs, 53 mutating**, with **28 input-taking** verbs, the help golden lists 109 verbs, and the data roots are 102.

### Pending setup gate

Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): while a repository has a pending setup (the record that a pull-request `repo enable` or `remote select` makes, shown by `repo inspect` as `setup`), one table decides what each verb does. A first call, an acceptance and a `--prepare` are gated alike, and a re-entry of the setup's own request is not, so that request continues. A refused verb answers `setup_pending`: blocked, exit 3, the message "The repository's Manyhands setup has not merged yet.", the recovery action `repo.inspect`, no data and every effect `not_requested`, and nothing is written, no request is recorded. For `ticket close --prepare` and `document promote --prepare` it is the envelope's code, not an entry of `data.blockers`. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): `ticket withdraw-closure` is gated as `ticket close` is: its prepare and its first call answer `setup_pending` the same way.

| Gate | Verbs |
| --- | --- |
| Refused for any pending setup, first-time or a change | `ticket close`, `ticket withdraw-closure`, `document promote`, `context cleanup`, `remote select`, `agent add`, `agent save`, `queue add`, `queue save`, `remote remove`, `repo enable` |
| Refused for a first-time setup only | `folder create`, `document create`, `document save`, `document move`, `document repair`, `ticket create`, `ticket save`, `ticket slug-assign`, `ticket repair`, `comment add`, `item sync`, `repo sync`, `item republish`, `item resolve-history`, `remote resolve-history`, `conflict resolve`, `context sync-local`, `context resolve-local`, `context retire` (the desktop's `context prepare` and `context release` are gated the same way) |
| Not gated | `repo create`, `repo remove`, `repo identity-set`, `repo setup-cancel`, `remote add`, every key and host verb, `operation resume`, `operation abandon`, `poll once`, `poll configure`, `poll pause`, `poll resume`, `index refresh`, `index rebuild`, and every read |

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr): `agent add`, `agent save`, `queue add` and `queue save` join the first row, taking `remote select`'s row of every total table (the one difference is the publication gate, which carries them). They answer `setup_pending` before the request is recorded, for a first-time setup and for a change alike (the refusal is the envelope's code, as the rest of this section says); the six reads of the Cycle are reads and are not gated.

A change leaves the repository enabled, so its other writes carry on in the current mode on the current remote; a first-time setup's repository has no configuration yet, so those writes wait. A setup that the local primary already holds (a merge, a squash or a fast-forward, brought in by `poll once` or a pull) is complete: the gate finishes it first, and refuses nothing. A record that cannot be read refuses the gated verbs with `recovery_required` (recovery `repo.inspect`, no `data.blocker`), never `setup_pending`, and refuses no other verb; `repo inspect` shows `setup` null with the problem `setup_unreadable`, and `repo remove` clears it. A setup request that the gate lets through is the one that made the record. The way out of a pending setup is its merge and a `poll once`, `repo setup-cancel`, or `repo remove`, which works with the root present or gone, finishes the setup's request as `cancelled` and leaves both setup branches for the person to delete.

### Publication gate

Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): a registration made with `repo enable --local-only` has **publication off** (`repositories.publication` is `off`; it is a registry setting that no commit holds, and every registration made before this Cycle is `on`). "Publication off" is a different thing from "no publication remote": a registration with publication on and no remote still answers `publication_remote_required` where it did, and still integrates a close or a promote locally with publication pending. A registration with publication off never reaches the remote at all. One table decides what each verb does. A refused verb answers `publication_off`: blocked, exit 3, the message "Publication is off for this registration.", no recovery action, no data and every effect `not_requested`, and nothing is written. A first call and a `--prepare` are gated alike, and the refusal is the envelope's code, not an entry of `data.blockers`. It is checked after the setup gate, again when the request is accepted (in the write transaction, so a setting changed between the first call and the acceptance still refuses and the acceptance rolls back) and again when an accepted request is entered again. An unregistered root passes the gate and the verb answers as before. A registry that cannot be read passes the first call's check and the `--prepare` check only, which the acceptance's own read then settles: the acceptance fails closed, answering `recovery_required` with nothing accepted, and an accepted request entered again keeps its record and answers with the read's error. Every other check outside the boundary refuses on a read that failed (`busy`, `index_unavailable` or `recovery_required`, as the read answers), where it never reads the setting as on: `operation resume`'s prepare, `host observe` and the other reads of a host, `remote history`, a poll by any entry (the desktop's included, where it is a failed read of the scheduler), and a comment's publication step (the comment stays saved and pending). An off registration never has a pending setup, because its enable never takes the setup route.

| Gate | Verbs |
| --- | --- |
| Refused | `item sync`, `repo sync`, `poll once` (with or without `--retire-completed`), `item republish`, `item resolve-history`, `conflict resolve`, `host approve`, `host replace`, `context retire`, `context cleanup`, `ticket close`, `ticket withdraw-closure`, `document promote`, `remote select` |
| Refused in the verb's own code, after naming its target or resolving the root | `operation resume` of a comment, a lifecycle record, a synchronization or a remote row; `host observe`, which answers before it reads the configuration or contacts a host; `remote history`, whose poll refuses |
| Carries | every other verb: `comment add` (its publication is `not_requested`), `agent add`, `agent save`, `queue add`, `queue save`, `context materialize`, `repo enable`, `repo remove`, `repo setup-cancel`, `operation abandon`, `operation resume` of a hand-off, a local row or a key operation, `remote add`, `remote remove`, `remote resolve-history`, `poll status`, `poll configure`, `poll pause`, `poll resume`, `index refresh`, `index rebuild`, `context release`, the local-sync verbs, the ticket, document, folder and repair verbs, every key verb and every read |

What a refusal and a carry do, as outcomes the tests pin:

- A refused verb's first call answers `publication_off` and records no request, as `setup_pending`'s does: the request is not replayable, and the same request sent again meets the gate again. Nothing is written: the request, remote, operation and lifecycle tables are unchanged.
- A refused verb's `--prepare` answers `publication_off` as the envelope's code.
- A request accepted while the registration was on and sent again after it was made off (a `repo remove` and a `repo enable --local-only` between) answers `publication_off` from its re-entry, runs nothing, and its record is deleted when its operation has no row, as it has none after `repo remove`; a record with a row stays accepted. A request that finished before the setting changed replays its recorded answer, unchanged, and runs nothing.
- `operation resume` of a comment, a lifecycle record, a synchronization or a remote row answers `publication_off` after naming its target and writes nothing; a hand-off, a local row and a key operation resume as before. In a registration made off only a comment can be named, since the other targets need remote rows that such a registration never makes and `repo remove` deletes.
- Every poll refuses: the desktop's, `poll once`'s, the retiring poll's and `remote history`'s, which answers `publication_off`. The automatic poll's eligibility answers not eligible for an off registration before it writes anything, so the polling state's `NotDue` clamp is not written, and the desktop never schedules the registration. `poll status` still shows the stored policy, which is not a poll.
- Every carrying verb runs as before and never contacts the remote: no remote operation row, observation, disposition, materialization or context-state row, and no attempt or outcome recorded. Local bookkeeping may change (the poll settings' policy columns, and `remote resolve-history`'s `history_unknown` and its marker).
- `comment add` answers `ok` with publication `not_requested` and nothing pending (see its row). Every other write already answered `publication: not_requested`.
- `repo enable` without the flag on an off registration answers `invalid_input` whatever the state of its configuration, so it never reaches the setup route.
- Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr): `agent add`, `agent save`, `queue add` and `queue save` carry. They commit to the primary and publish nothing (`repo sync` does), so a registration made off is not refused them and answers `ok` with `effects.publication` `not_requested`, as every other write does; the reads of the Cycle carry too.

`context cleanup`, `context retire`, `item resolve-history` and `remote history` answer `publication_off` too but have no row in the recovery tables, because none is in a family of those tables; this subsection documents them. The recovery tables hold one row for each family that has a refused verb.

**Not covered.** A setting changed by another process while an operation is in flight (a poll or `host observe` past its check, a synchronization past its acceptance) is not refused: the setting changes only by `repo remove` and `repo enable`, so let running work finish first. Library functions that no front end calls directly (such as `observe_publication_remote`, `synchronize_remote`, `close_ticket`, `promote_document`, `withdraw_ticket_closure` and `verify_ssh_transport`) are outside the gate: a front end that calls one must add its own check. **Publication off is not a trust boundary.** It stops this tool's own commands from reaching the remote and keeps its work local; Git, another tool, or anyone with the clone can still push, and a person who removes the registration and enables it again changes the setting.

### Definition writes

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-1; the Cycle document's K-8 to K-10, decisions 1, 2, 5, 12 and 14, and the rulings of its execution). `agent add`, `agent save`, `queue add` and `queue save` write one definition file to the root's primary branch: `.manyhands/factory/agents/<name>.md` for an agent, `.manyhands/factory/workflow.toml` for a queue. They take `--repo` (the registered root, which must have the primary checked out), a JSON `--input` and `--request-id`, and are unconfirmed: `--prepare` and `--confirm` answer `not_confirmable`. Each commits exactly one file and publishes nothing (`repo sync` does); uncommitted changes to other paths neither block a write nor enter its commit. One binding, `DefinitionWriteBinding`, serves the four over one journalled operation whose action is `write_definition`. The setup gate refuses them and the publication gate carries them (the two tables above).

**Inputs.** Each is one closed object, with a schema under `schemas/input/v1/` and an example under `tests/fixtures/cli_input_v1/`:

| Verb | Required | Optional | Schema / example |
| --- | --- | --- | --- |
| `agent add` | `name`, `harness`, `take`, `body` | `model`, `may_set` | [schema](../../schemas/input/v1/agent_add.schema.json) / [example](../../tests/fixtures/cli_input_v1/agent_add.json) |
| `agent save` | `name`, `observation`, the string `agent show` returned | `harness`, `model`, `may_set`, `take`, `body`; a member sent replaces the file's, and `null` clears `model` or `may_set` | [schema](../../schemas/input/v1/agent_save.schema.json) / [example](../../tests/fixtures/cli_input_v1/agent_save.json) |
| `queue add` | `name`, `owner` | None. | [schema](../../schemas/input/v1/queue_add.schema.json) / [example](../../tests/fixtures/cli_input_v1/queue_add.json) |
| `queue save` | `name`, `owner` | None. | [schema](../../schemas/input/v1/queue_save.schema.json) / [example](../../tests/fixtures/cli_input_v1/queue_save.json) |

`take` is an array of closed objects, one for each alternative, whose members are the conditions of the Implementation Queues RFC (each optional): `queue`, `status`, `type`, `project`, `team` and `assignee`, each an array of text, `no_assignee` (`true`), `priority` (an array of integers), `readiness` (`ready`), `metadata` (an array of closed `{key, value}` objects, the value text, an integer or a boolean, so that no input object is open), `person_commented_since` (`true`) and `changed_since` (text). The agent file keeps YAML's mapping for `metadata`, so JSON and YAML spell it differently. A member the schema allows is checked against the definition rules (an empty list, an unknown status, a reserved status in `may_set` and the rest), and a problem the written file would have and its base did not is `invalid_input`; problems elsewhere in the set do not refuse the write. Before anything is written the writer also refuses an agent name that is not `^[a-z][a-z0-9-]{0,63}$` (so that no path can leave `agents/`), a queue name or an owner that fails the queue and identity rules of the ticket fields, and a `metadata` condition that names one key twice, each as `invalid_input`.

**What is written.** A write commits from Git objects first (a blob, a tree from the accepted tip with that one blob, and a commit on the primary whose only parent is that tip), and only then brings the Git index entry and the working-tree file of its one path up to the commit, when each still holds the file the write replaced; an edit that landed in between is kept and shows as a change against the new commit. The commit message is `Add agent <name>`, `Change agent <name>`, `Add queue <name>` or `Change queue <name>`, a blank line, and the trailer `Manyhands-Operation: <operation id>`, by which a retry finds its own commit (the design's R-22 named the subject alone). The commit's author and committer are the repository's commit identity, read as `remote select` and ticket saves read it, and a write without one answers `identity_required`. An agent file is written whole, its front matter in the key order `harness`, `model`, `may_set`, `take`, then the body, so comments in an agent file's front matter do not survive an `agent save`; `agent save` refuses with `invalid_input` a base whose front matter does not parse or holds a key the writer does not know, so that no text a person wrote disappears. `queue add` and `queue save` edit the one queue's `[[queue]]` table by byte offsets and keep every other byte of `workflow.toml`, comments, layout and line endings included; a new queue's table follows the last `[[queue]]` table, and a `workflow.toml` that does not parse, or that writes its queues other than as `[[queue]]` tables, is `invalid_input`. Workflow keys other than the queues are edited by hand.

**Answers.** A refusal that no request was recorded for (`none`) is made before the request is accepted, so the same request sent again meets the same check. A refusal marked `kept` finishes the accepted request, and the same request sent again is given the same answer byte for byte.

| Condition | Code | Exit | Record |
| --- | --- | --- | --- |
| A setup is pending | `setup_pending` | 3 | none |
| The input is malformed: a missing or unknown member, a wrong type; or a form the writer refuses before anything is written: an agent name that is not `^[a-z][a-z0-9-]{0,63}$`, a queue name or an owner that fails its rule, a `metadata` key given twice | `invalid_input` | 2 | none |
| The committed configuration at HEAD is in pull-request mode | `pull_request_mode` | 3 | none |
| The root is not a registered repository, or cannot be opened | `repository_not_registered`, `repository_inaccessible` | 3 | none |
| Another operation holds the repository | `busy` | 5 | none |
| Another operation is stopped, and is named | `recovery_required` | 3 | none |
| The write's own commit cannot be told from the primary's history (more than one commit carries its trailer, or the one found fails the shape check) | `recovery_required`, naming the operation, which offers `operation abandon` | 3 | the request stays accepted |
| The configuration is invalid | `invalid_configuration` | 3 | kept |
| The configuration turned to pull-request mode since the request was accepted | `pull_request_mode` | 3 | kept |
| The primary is not checked out (a detached HEAD included) | `wrong_branch` | 3 | kept |
| The file the write touches differs between HEAD, the Git index and the working tree, by Git's status of that one path with its filters, so that a line-ending conversion is no change | `worktree_not_clean` | 3 | kept |
| `agent add` of a name whose file exists with other content; `queue add` of a queue the workflow has with another owner; a parent of the path, in the commit, the index or the working tree, that is a symbolic link or a file; or a path that is itself a symbolic link, an executable file or a tree | `occupied_path` | 2 | kept |
| `agent save` of an absent agent; `queue add` or `queue save` with no `workflow.toml`; `queue save` of an absent queue | `path_not_found` | 2 | kept |
| `agent save` over an agent file whose front matter does not parse or holds an unknown key; `queue add` or `queue save` over a `workflow.toml` that does not parse or writes its queues other than as `[[queue]]` tables; a file the write produces with a problem its base did not have | `invalid_input` | 2 | kept |
| `agent save` whose `observation` no longer matches the file; the primary moved after the request was accepted and before the write read it, or before its commit | `external_change` | 3 | kept |
| No commit identity | `identity_required` | 3 | kept |
| The write changes nothing: `agent add` of an agent file with these bytes, `queue add` of a queue with its owner, `queue save` to the owner it has | `already_applied` | 0 | kept |
| The commit is made and its index hand-off is owed | `discovery_pending` | 4 | the request stays accepted, and the same request completes the hand-off |
| The same request again | the stored answer, byte for byte | | |

**Data.** The answer's data is `definition_write` ([schema](../../schemas/v1/definition_write.schema.json)), every member always present: `type` (always `definition_write`), `path` (the file's repository path), `name` (the agent's or the queue's), `source` (the normalised URL the approval is keyed by, or null for a registration without one), `change`, `digest` (of the file as it stands after the write, 64 lowercase hexadecimal characters) and `approval`. `change` describes the file the write touched, so it is `added` when the file was not there and `changed` when it was (a `queue add` to an existing `workflow.toml` is `changed`), and null for `already_applied`. The write's commit is `effects.commit_oid`, with `effects.write` `written`, `checkpoint` `committed` and `publication` `not_requested`.

**Approval by write** (decisions 1 and 2). The factory runs only the version of a file the operator approved on its machine. Right after its commit, under the repository lease and in one store transaction, a write records approval of the digest it wrote when the service has a factory directory and the repository has a URL (the next section) and the file it replaced was absent or was the approved version (its digest equals the stored one); a file that was not the approved version, a pulled change nobody reviewed, is not approved by being written over, so the write commits and says the file still waits. The answer's `approval` is `recorded` (the store holds the digest it wrote, including when it already did), `waiting` (the replaced file was not the approved version), `unrecorded` (the store could not be written: the commit stands) or `not_applicable` (no factory directory on disk, or no URL), and is null for `already_applied`, which records nothing. Between a write and its publication a running dispatcher sees the older published version as waiting and pauses the agents it affects until `repo sync`.

**A stopped write** (decisions 12 and 14). The write journals its intent first and is finished by sending the same request again, which finds its own commit even when the primary has moved on since. The recovery uses only what the boundary records for a request, its acceptance position (the primary's tip when it was accepted), with Git and the factory's store; no registry column was added. A first run reads the primary's tip once, under the lease, and answers `external_change`, with nothing written and the request finished, when that tip is not the acceptance position (a `repo sync`, a close, a promote, another write or a person's commit moved the primary while the request waited for the lease), so that a retry tells a write that never committed (the primary is still at the acceptance position) from one the repository moved under. A retry finds its own commit by walking the primary's history down to the acceptance position and selecting by the trailer; exactly one match whose shape checks (one change, at the path, to the blob the writer produces from the base) is its own, and more than one match, or a failed check, answers `recovery_required` naming the operation, so that `operation abandon` is offered. `operation resume` of a stopped write answers `original_request_required`, naming the request, as for every other local write, until the write's index hand-off has begun (the generic hand-off resume applies from then on); `operation list` shows it as `write_definition`, and while it is stopped the other writes and `remote select` answer `recovery_required` naming it. The outcomes, each pinned by a test:

| State met | The same request sent again |
| --- | --- |
| Interrupted before the intent was journalled | Starts again from the first check; nothing was written. |
| Intent journalled, no commit made, the primary still at the acceptance position | Makes the commit and finishes, answering as a first run does. |
| Intent journalled, no commit of this write in the history, the primary moved | `external_change`; the request is finished and nothing of the write is left. |
| The commit made, the step that records it not yet journalled | Finds its own commit, runs the approval transaction again (it gives the same answer, and is skipped when `factory approve` approved the file after the write began) and finishes. |
| The commit recorded, or the index hand-off begun | Finishes what remains; its approval is only read, never written: `recorded` when the store holds the written digest, otherwise `waiting`, `not_applicable` or `unrecorded` as the store and the URL allow. |
| The path edited or staged by a person after the clean check | The commit stands, an index entry or file that no longer holds the replaced file is left as it is, and the edit shows as a change against the new commit. |
| The commit refused because the primary moved | Nothing written to the index or the working tree; `external_change`. |
| HEAD detached, or another branch checked out | `wrong_branch`; nothing is committed onto another branch. |
| `operation abandon` | Ends the write: before the commit nothing is left; after it the commit stands, `paths` names the definition path when its index entry or file differs from the commit, and an approval not yet recorded is not recorded, so the file waits for `factory approve`. |

Known limits: a reset of the primary to exactly the acceptance position after the commit makes the retry commit again, and an approval recorded before its commit was reset away stays in the store, so the file at the tip then waits; a retry whose approval is only read answers from the store as it now stands, so a first run's `unrecorded` or `not_applicable` can read back as `waiting` when the store changed since, a different word and never a wrong approval; an owner's approval made in the same second the operation began, even just before it, reads as later, so a retry that finds its commit before the step that records it (the fourth row above) answers `waiting`.

### Definition reads and `factory approve`

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-1; the Cycle document's K-6, K-7 and K-11 to K-14, decisions 3, 8, 9, 10, 11, 13 and 15, and the rulings of its execution). The rows above give each verb's data; this section gives what they read and how.

**Which tip.** `agent list`, `agent show` and `agent check` read the set at the root's **local** primary, `refs/heads/<primary>`, from Git objects (decision 3), so what a write committed shows at once; each file says whether it matches the **published** primary, `refs/remotes/<publication remote>/<primary>`, which is what the factory runs. They read refs and not the working tree: they need neither the primary checked out nor a clean working tree and refuse in no mode, a pull-request repository included (decision 10, a departure from the Implementation Queues RFC's "Definitions" bullet, which asks the checkout and refuses a pull-request repository of all seven `agent` and `queue add|save` commands; only the four writes check them). `queue list` and `queue show` also read the local primaries of every registration. `factory approve` reads the published primary of each registration in the factory directory's own data directory, as last fetched. A set is one repository's `.manyhands/factory/` at the tip read, and it exists when the tip holds a `workflow.toml` or an agent file; a directory holding only other paths is no set. The definition files are Git objects, so a path that is not a regular blob of mode `100644`, a blob over 256 KiB or one that is not UTF-8 is a problem of its file (`not_regular`, `too_large`, `not_utf8`) and the file is invalid.

**A repository's URL.** A registration's URL is the fetch URL of the publication remote its configuration at the local primary names, normalised, for both tips; the configuration at the published tip gives only the mode (ruling 3-4). Normalisation drops the user, lowercases the host, drops port 22, trims slashes and one trailing `.git`, and keeps the path's case, so `ssh://git@Host:22/org/repo.git/` and `git@host:org/repo` are equal. `serves` takes `ssh://[user@]host[:port]/path` and `[user@]host:path`, and any other form is the problem `invalid_url`. A one-letter host in the second form is a Windows drive letter, as Git reads it, so `c:org/x` is `invalid_url` and a remote at `C:\x\hub` or `C:/x/hub` has no URL. A registration without a publication remote, with a remote the clone lacks or with a URL that does not parse has no URL and is governed only by its own set; where approvals are read, which no command does yet (the library's `governance` takes approved coverage for the dispatcher of a later Cycle; the reads pass none, and `factory approve` computes no governance), one that has a configuration and no URL is `unreadable`, with the code `publication_remote_required`, so that a pulled configuration change cannot remove a hub's approved coverage by removing its URL. `factory approve` lists such a registration under `unread` with the reason `no_url` and a null code. A registration with a pending enable setup has no configuration and no set, and is not unreadable; one with a pending change setup keeps its set.

**Governance.** Each registration of the data directory in use has one governance: `none` (no set covers it: no agents), `governed` (one source covers it), `conflict` (two or more sources cover it: every agent pauses for it, the sources named, while other registrations carry on) or `unreadable` (its own set could not be read, with its code; it covers nothing it can be sure of). A set covers its own registration and every registration whose URL equals one of its `serves`, even when the set is invalid so long as its workflow parses as TOML, so that a broken hub pauses its repositories and leaves them to no other set; registrations with one URL are one repository and are governed alike, and their sets are one source when their definition files are byte for byte the same, and a conflict when they differ or a file was not read (decision 11). While any registration is `unreadable`, every other registration's governance is `complete: false` and `unreadable` names the broken ones, and the dispatcher, a later Cycle's, is to pause agents for such a registration (decision 9). A `serves` URL that matches no registration is the problem `unmatched_url`, which invalidates nothing. `agent list` gives each file's own problems and no more: the set's own problems (`unexpected_path`, `workflow_missing`) and the `unmatched_url` problems of the root's own workflow are in `agent check`'s `problems`. A source is named by its first root in byte order, and `covers` names every registration a set governs or contests. The `agent` reads and `queue` reads judge the tips alone, and so does every command today: approved coverage is library behaviour for the dispatcher of a later Cycle (`governance` with approved coverage, from `approved_coverage`). Where approvals are read, a source also covers by the `serves` of the workflow the store holds as approved, so a pulled change can add coverage and not remove it: a hub whose workflow or whole factory directory was deleted, whose workflow does not parse or drops a repository, or whose configuration turned to pull-request mode keeps covering until the change is approved, the hub returns to direct mode, or the operator unregisters it (decisions 13 and 15). A registration with an approved workflow and no set joins the source of its URL when another registration of that URL has a set, and otherwise is one source covering by the approved `serves`; agent approvals alone make no source.

**`agent show`'s `take`.** Each alternative is a closed object in the spelling of `agent add`'s input, a condition it does not state `null`, readiness not a member (every alternative takes ready tickets), except that a `metadata` value is shown as text: a condition compares the value as text, as `--metadata key=value` does, so a number or a boolean the file holds reads back as `"5"` or `"true"`, and a `take` echoed into `agent save` writes the text and not the number.

**`queue list` and `queue show`.** A queue appears once, by name, with its `repositories`; the owners of a queue in a repository are those each covering workflow that declares it gives (one when the repository is governed, several in a conflict, none when no covering workflow declares it, which marks it undeclared there), and a registration that could not be read is listed under `unreadable` with its code while the others are still given. A ticket is open when it is not closed, and a closing ticket is listed and marked `closing`. Tickets are in ready order across repositories, priority then oldest first, tickets without a priority last.

**The factory approval listing and its approval.** The listing and the approval above share one read: for each registration with a URL, a set (or none) and a published primary, every definition file whose digest differs from the store's approved digest, or has none, waits, one entry for each `(source, path, digest)`; an agent file absent at a tip never waits, a `workflow.toml` absent at a tip whose approval exists waits as a removal, and an approved removal is kept, so the file waits again only if it comes back. A removal's entry carries its own token as its `digest`, the BLAKE3 hash of the domain tag `manyhands definition removal v1`, the source, the path and the approved digest's 64-character hexadecimal text, each preceded by a zero byte, so that anyone can recompute it from the listing (which gives the source, the path and `approved_digest`) and it can never equal a file's digest. A removal is listed only when no readable registration of that URL holds the file at its published tip: a clone that lacks `workflow.toml` does not remove what another clone of the same URL still holds, so a stale clone cannot offer the removal that would strip the hub's approval. `factory approve` is unconfirmed (decision 8): the digest binds an approval to the content the listing showed, in place of a confirmation as `host approve` has, so it takes no `--prepare` or `--confirm` and keeps no request record, and approving twice answers `already_applied`. `factory approve --digest <d>` approves in one immediate transaction of the store every entry with that digest or token; each approval names the digest that was reviewed and the stored state it expects to replace, both checked inside the transaction, so no approval can record content nobody was shown, and a row changed since the listing is `external_change` and approves nothing. A stored row whose digest or source does not check is an error (`internal_error`) and not an empty approval, a failed diff is an error and not an empty diff, and a diff is made as text even where a NUL byte would make Git call the file binary, so that every approved byte was shown. The factory directory is the one `MANYHANDS_FACTORY_DIR` names, above; a factory directory without a store, or with a store whose approvals table is not there, holds no approvals, opening a store never truncates it, and `factory approve` opens the factory's registry as every read opens its data directory, migrating it, so a newer CLI migrates the dispatcher's registry one way as any newer read would. Approving is the person's: the skills hand `factory approve --digest` to the person, and a test pins that rule; the listing is a read an agent runs alone. Human output escapes the diff, an agent's body and every other printed field line by line, so no control character and no format character (Unicode category Cf) reaches the terminal: each is printed as `\u{…}`, so that no approved byte is hidden. JSON output carries the text unchanged.

**`factory approve --digest`.** With no factory directory it answers `path_not_found`, and a digest that is not 64 lowercase hexadecimal characters is `invalid_input` (exit 2); the rest is above. "The listing" that each row is compared against, above, is the command's own re-read at the time of `--digest` (design Part F), not the listing the operator last saw: a row that changed between the operator's reading and the command is not noticed by that comparison, and the content is still bound by the digest, which the approval names.

### Authoring reads

Amended 2026-10-24 by C3: `path observe --repo <root> --path <path>
[--context <worktree>]` reports what is at a canonical item path or listed
nonconforming path, including another item's file in the named context. The
context must be the repository root or an indexed active item context;
an inactive context or escaping path is `invalid_path`. `--path` is relative
to the repository; `--context` is relative to the invocation directory.
Omitting context selects primary. For a move, observe the destination in the
context returned by `document show --id`, or primary if the document has no
context. Repair observes its nonconforming source on primary.

`ticket check --repo <root> --id <ULID> [--deps <ULID,...>] [--parent <ULID>]`
requires at least one relationship flag. Give `--deps` once; a repeated flag
keeps its last value. Malformed or empty ULID elements are `invalid_id`.
This checks exactly the complete proposal: omitted `--deps` means no deps,
omitted `--parent` means no parent, rather than retaining stored values.
To preview a save changing only one relationship, also supply the other's
current value from `ticket show`. For the same complete proposal the check
and write give the same rejection. Rejection appears in `data.rejection`
inside a successful `ok` read, exit 0; callers must inspect it. Both reads
refuse mutation options and perform no canonical write, refresh or network work.

### Index maintenance

Amended 2026-10-24 by C3: `index refresh` and `index rebuild` are unconfirmed
F2 mutations, not reads. Each executes one local operation and exits, takes
no `--input`, and requires `--request-id` in JSON/noninteractive execution.
Following an `index.refresh` or `index.rebuild` recovery action therefore
requires allocating an ID. Successful work returns `ok`, null data and
discovery `current`; a fresh explicit index operation is not a no-op.

The owner-approved Task 0 root-selection exception applies to `index rebuild`:
its binding propagates only `repository_not_enabled` from ordinary root
resolution, then checks the selected Git repository's own workdir. It does
not promise `not_repository_root` for a linked root; an interior path is
`invalid_path`. This source-inspected behavior is not proof of success for
every linked-root situation; C3 passes it through without a root guard. See
the [C3 API audit](../research/wave-03-api-audit.md#wave-03-cli-cycle-c3-refresh-2026-10-24).

### Registration removal targeting

Amended 2026-10-19 by defect ticket `01M4R19P943QZKHHKRXV2D2TP2`.
Amended 2026-10-20 by C2: `repo remove` now exposes this library mutation contract.

`repo remove` selects a registration before requiring a live Git repository.
When the root is missing or its directory no longer contains `.git`, callers
use the exact stored absolute root returned by `repo list` or a prior preview.
This includes the stored Windows canonical prefix. Live relative paths and
resolvable aliases retain normal canonicalization; a missing alias's former
target is not guessed. An interior directory or linked worktree does not select
its owner's registration for removal. Unknown missing paths retain
`invalid_path`; permissions, broken Git indirection and corrupt metadata are
errors, not evidence that a repository is absent.

The same explicit confirmation is required for an unmounted and a deleted
root. The preview identifies the stored root and registration time and lists
registration, index, operation-record and remote-state removal. Repository
files, Git state, recoverable drafts, shared keys and host trust are preserved.
Cached accessibility from `repo list` is not used to authorize removal.

A matching persisted request can replay after both the directory and the
registration have gone. An accepted request whose removal completed but whose
result was lost reconciles to `already_applied`; its own pending removal can
retry under the same operation ID. Command, scope, target and digest checks
still reject reuse of an ID for another request. Fresh execution compares the
previewed registration again under the deletion guard. Registration stamps
retain their existing ID/time semantics, including the separately documented
same-second replacement limitation in the
[implementation plan](../plans/2026-10-19-missing-repository-registration-removal-implementation.md).

The registry-only path preserves unrelated unfinished local/remote operations,
promotion/closure recovery and accepted requests. It returns `recovery_required`
for those blockers, or the existing retryable busy result while an active poll
is asked to yield. It never implicitly abandons that work. A live repository
continues to require its Git lease. A root or lease replacement detected while
acquiring guards produces a retryable busy result.

### Onboarding identity

Amended 2026-10-23 by defect ticket `01M5MAVV5CQE98Q9P2GG9T4FP9`.

`repo create` and `repo enable` commit only as an identity Git carries
unchanged. A name and an email each hold no control character. Git's
signature must also give both back as they were supplied. Git refuses `<`
and `>`, and trims white space and `, : ; " \ '` from either end. So a value
that it would trim, or that trims to nothing, is refused too. An email
needs no `@` here; `repo identity-set` keeps its stricter rule. A supplied
identity that fails is `invalid_input` at preview and in the domain. One
from Git's configuration counts as missing: inspection reports an identity
as required, and the command answers `identity_required`. In both cases the
refusal comes before any write. The first configuration level that holds a
whole pair decides the identity, and no lower level stands in for it.
The same resolver serves every command that commits as Git's configured
identity. So item and comment saves, repair, and the publication-remote
change also treat an unusable configured identity as missing, and
`repo identity` reports it as `none`.

Amended 2026-10-24 by C3: C3 adds no identity prompt. A missing usable identity
on a save returns `identity_required` with `repo.identity_set`. After
`repo identity-set`, read a fresh observation through `document show` or
`ticket show`: the refused save can have allocated a new context covered by
the token. Retry with that observation under the same request ID, which is
free because the refused save deleted its record. `initials_required` on
new ticket creation is refused before acceptance, so that ID is also free:
set initials with `repo identity-set` or supply `initials` on the retry.

### List ordering

List ordering is deterministic: repositories by normalized root, documents by
relative path then ID, tickets by latest content-change time descending then ID,
and operations by start time then ID. Comment ordering remains schema-defined.
Ticket list supports exact `--status`, `--type` and `--project` filters, plus
`--closure open|closed|all` (default `all`). Closure filtering uses lifecycle
metadata, independently of free-form status text. Lists
return all matching results in v1; silent truncation is forbidden. Paging is a
future additive contract, not an undocumented default limit.

Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): `--closure` takes `open|closed|closing|all` (default `all`): `open` matches `open` and `closing` tickets, `closing` only `closing` ones and `closed` only `closed` ones. A ticket whose own branch's copy holds a closure that the primary's copy does not hold reads `closing`, in either mode; one whose primary's copy holds a closure reads `closed` with the primary's `closed_at` and `closed_by`. So `closure.state`, `deps[].state`, `parent.state` and a tree line's state can read `closing`, and `closure.publication` (`published` or `pending`, null in a list, for any other state and in direct mode) and the item's `pull_request` (the link record's link; null in every list, for a document and for a ticket with none) are filled by `ticket show` and `ticket show --path` only. A closing ticket counts as open for its dependents, which read blocked with the new readiness reason `closing_dependency` (in place of `open_dependency`); `ticket ready`, `ticket blocked`, `ticket plan`, `ticket critical-path` and `ticket list --ready` and `--blocked` leave closing tickets themselves out, `ticket plan` keeping every batch's number and `ticket critical-path` giving a closing ticket no length. Human `ticket show` prints `Publication: pending` or `Publication: published` and the link's line when the item has them. Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): the item's `pull_request` is no longer null for every document: `document show` and `document show --path` fill it for a document read from its active context (the `document show` row above), and a ticket's stays as stated here. Every list, and a document with no link row or no active context, keep null.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): `ticket list`, `ticket ready`, `ticket blocked`, `ticket plan` and `document list` take `--metadata key[=value]`, which filters by an item's project-defined front-matter keys (the `unknown_metadata` a read reports). It is the one repeatable option, and every one given must match. The text splits at its first `=`. A key alone matches an item that has the key, whatever its value, `null` included. `key=value` matches a key whose value is a string equal to the text, a number or a boolean whose JSON text equals it (`3`, `-2`, `3.5`, `true`), or a list with an element that matches by those rules; `key=` matches the empty string. A `null`, a map or a nested list never matches a value. Text is compared exactly and case-sensitively, as `--status` is. A nonconforming entry has no metadata to match and is listed whatever the filter. An empty key, and a key that the kind's `unknown_metadata` can never hold (`id`, `manyhands_managed`, `manyhands_kind` and `title` for a document; those and `type`, `status`, `project`, `team`, `closed_at`, `closed_by`, `slug`, `parent` and `deps` for a ticket) are a `usage_error`, exit 2, not an empty list; other `manyhands_*` keys may be filtered on. A build without this option answers `usage_error` for `--metadata`.

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): `ticket list`, `ticket ready`, `ticket blocked` and `ticket plan` also take `--team`, `--queue`, `--assignee` and `--priority`, and `--status`, `--type`, `--project`, `--team`, `--queue`, `--assignee` and `--priority` are each repeatable, so `--metadata` is no longer the one repeatable option. A flag given more than once matches a ticket whose value is any of those given; different flags must all match. `--metadata` keeps its rule that every one given must match, and `--slug` and `--closure` take one value, as before. Values are compared exactly and case-sensitively, as `--status` is, so `--queue ""` is accepted and matches no ticket. `--priority` takes one to ten ASCII digits whose value is at most 2147483647; any other text (`+1`, `0x1`, `1.0`, `-1`, `00000000001`) is a `usage_error`, exit 2. `--no-queue` and `--no-assignee` select tickets without a queue or an assignee; given with `--queue` or `--assignee` respectively, they are a `usage_error`, exit 2. A field that reads as absent, an invalid value included, counts as absent in a filter. As before, a filter chooses which tickets are returned and never decides readiness or a plan's batch numbers, and `ticket critical-path` takes no filter. The help lists the new options, and `--status`, `--type` and `--project` say they repeat. A build without these options answers `usage_error` for each new one, and keeps the last value of a repeated `--status`, `--type` or `--project`.

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): `ticket ready` and `ticket blocked` list tickets by priority, smallest first, with tickets without a priority after every ticket with one, and then by ID, which is creation order, oldest first, in every repository; this replaces the ticket list ordering that the [ticket relationships RFC](ticket-relationships-and-short-codes.md#queries) gave them. The tickets in each batch of `ticket plan` are in the same order; the batches, their numbers and the unplannable tickets' ID order do not change, and `ticket critical-path` is unchanged. `ticket list` takes `--order changed|priority`, default `changed`, which is the ordering stated at the top of this section; `priority` is the order of `ticket ready`. In either order the nonconforming entries follow the tickets, as before. `ticket list --ready` and `--blocked` take the order `--order` gives, so without `--order` they keep the list ordering. `ticket ready`, `ticket blocked`, `ticket plan` and `ticket critical-path` take no `--order`.

Repair cannot bypass identity uniqueness, a closed ticket's lifecycle fields,
or the prohibition on reopening. Assigning an ID to marker-only content is an
explicit adoption effect in the confirmation preview. Existing valid IDs remain
unchanged.

Amended 2026-10-24 by C3: `folder create` works on primary only, under `docs/`,
with no item/context selector, following F2's
[Departures from the RFCs](../plans/2026-10-08-wave-03-foundation-02-replay-confirmation-and-bridges-design.md#departures-from-the-rfcs).
An empty folder is local and invisible to Git until it holds tracked content;
creation refreshes discovery but implies neither publication nor a
placeholder-file commit. An existing directory is a fresh-request no-op
that still refreshes discovery.

The [ticket relationships and short codes RFC](ticket-relationships-and-short-codes.md#cli)
extends this taxonomy, as amended on 2026-10-07. It adds `ticket ready`,
`ticket blocked`, `ticket deps`, `ticket children`, `ticket cycles`,
`ticket plan`, `ticket critical-path`, `ticket find` and
`ticket slug-assign`, and optional relationship, initials and prefix inputs
on existing ticket, identity and repository verbs. `--id` still takes only a
canonical ULID; a short code is a search key and is rejected as an item ID.

## C2 mutation options and input schemas

Amended 2026-10-20 by C2. Selectors remain flags; all other mutation values
arrive in one `--input <file|->` JSON object. Every mutation declares
`--prepare` and `--confirm <ULID>`; unconfirmed verbs answer `not_confirmable`.
Request and confirmation IDs must be canonical ULIDs, as must `--key-id`.

| Verbs | Required | Refused |
| --- | --- | --- |
| `repo create`, `repo enable`, `repo identity-set`, `remote add`, `remote remove`, `remote select`, `host approve`, `host replace` | `--repo`, `--input` | — |
| `repo remove`, `repo setup-cancel` | `--repo` | `--input` |
| `key generate`, `key import` | `--input` | `--repo` |
| `key select`, `key remove`, `key delete` | `--key-id` | `--repo`, `--input` |
| `key clear` | — | `--repo`, `--input` |
| `host observe` | `--repo` | `--input`, `--request-id`, `--prepare`, `--confirm` |
| `request show`, `request cancel` | `--request-id` | `--repo`, `--input`, `--prepare`, `--confirm` |
| Noninteractive/JSON mutation execution | `--request-id` | — |
| Every mutation | — | `--prepare` with either `--request-id` or `--confirm` |

Confirmed C2 mutations are repo create/enable/remove/identity-set, remote
remove, key delete and host approve/replace. All other C2 mutations are
unconfirmed. `--prepare` takes no request ID and allocates none.

Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): `repo setup-cancel` is a confirmed C2 mutation too.

Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): `repo enable` has its own options: the C2 mutation options and the flag `--local-only` (no value, default false; "Register with publication off: nothing is published, synchronized or polled."). `repo create` does not take it. The flag is not an input field, so `repo enable`'s input schema is unchanged.

Each input-taking verb publishes a closed schema under `schemas/input/v1/`,
named `<resource>_<verb>.schema.json` with hyphens replaced by underscores.
The shared `commit_identity.schema.json` is reached by `$ref`. Required fields
are listed below; optional does not mean nullable unless explicitly stated.

| Verb | Input fields |
| --- | --- |
| `repo create` | Required string `primary_branch`; optional object `identity` with required strings `name`, `email`; optional string `ticket_slug_prefix`. |
| `repo enable` | The `repo create` fields, and (amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se)) optional string `publication_remote`, optional `integration` (`direct` or `pull_request`) and optional object `forge` with optional strings `kind`, `web_url` and `pull_request_url`, closed. |
| `repo identity-set` | Required strings `name`, `email`; optional string-or-null `initials` (unchanged/clear/set as above). |
| `remote add` | Required strings `name`, `url`. |
| `remote remove` | Required string `name`. |
| `remote select` | Required string-or-null `name`; null clears the selection. Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): optional `integration` (`direct` or `pull_request`) and optional object-or-null `forge` (an absent `forge` leaves the `[forge]` table, null removes it), with the `forge` fields of `repo enable`. |
| `key generate` | Required string `label`; required `protection`: `passphrase` or `none`. |
| `key import` | Required strings `label`, `private_key_path`; optional string `public_key_path`. Both paths are invocation-relative. |
| `host approve` | Required strings `authority`, `algorithm`, `fingerprint`; authority uses the host selector's syntax. |
| `host replace` | Approve fields plus required string `old_fingerprint`. |

Input is read after service opening, once to EOF for stdin. A leading UTF-8
BOM is skipped. Unreadable/empty/non-UTF-8 input, malformed JSON, non-object
values, duplicate keys at any depth, unknown fields, missing required fields,
wrong types and invalid enum values are `invalid_input`, exit 2. Human input
diagnostics name the escaped field and problem, never its value. `passphrase`
is an unknown field; input provides no secret channel. Content validation is
the library's, not a second CLI policy.

Input compatibility is distinct from output compatibility: adding an optional
field or accepting a new enum value is non-breaking. Adding a required field,
removing/renaming a field, narrowing a type/enum or changing its meaning requires
a new input version. Input objects are closed, but only required fields occur
in `required`; the output all-properties rule does not apply to optional input.
Input `ticket_slug_prefix` maps to published preview field `slug_prefix`.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): the input objects of `ticket create`, `ticket save`, `document create`, `document save` and `comment add` take an optional member `metadata`, whose schema is `{"type": "object"}` with open members. It is the one open object in an input schema: its keys are the project's own, so the schema cannot list them, and the library's rules (the [canonical RFC](canonical-content-and-comment-schema.md#markdown-front-matter), amended the same day) say which it refuses. Every other object stays closed. A refused key, a `null` member in a create or an add, a key named twice, a value nested deeper than 64 lists and maps, and a value that does not read back as written from its YAML are `invalid_input`, exit 2, and write nothing. Human output names the escaped key and the reason ("Input field metadata.<key> is refused: Manyhands owns this key", and the like) and never the value. The JSON answer is `invalid_input` with no detail, as for every input error. The CLI runs the library's check while it reads the input, before any read that fills a save's draft fields.

## C3 authoring options and input schemas

Amended 2026-10-24 by C3: the nine closed input schemas and example inputs
below extend the C2 input contract. Required fields are strings; optional
fields are strings unless marked nullable or arrays. `item_id` must be a
canonical ULID (`invalid_input` if malformed); malformed `--id` is `invalid_id`.
Relationship strings pass to the library, which returns `invalid_relationship`
for malformed IDs, unlike `ticket check`'s CLI-parsed flags. Unknown fields,
including `slug`, `closed_at` and `closed_by`, are refused as `invalid_input`.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): `document create`, `document save`, `ticket create` and `ticket save` also take an optional `metadata` object, so the "closed" in "nine closed input schemas" holds for every object but `metadata`. An unknown field other than these is refused as before, and so is `metadata` itself on a verb that does not take it.

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): the input objects of `ticket create` and `ticket save` also take the optional members `queue` and `assignee`, whose schema is `{"type": "string"}` (on save `["string", "null"]`), and `priority`, whose schema is `{"type": "integer", "minimum": 0}` (on save also `null`). The objects stay closed: `worker` and `worker_since` are unknown fields, refused as `invalid_input`. The schemas hold no upper bound for `priority`: the CLI and the library refuse a value above 2147483647, and a queue or an identity that is not in the forms of the [canonical content schema](canonical-content-and-comment-schema.md#tickets), with `invalid_input`; human stderr names the field and the form it should take and never the value. The schema language accepts `1.0` as an integer, which the CLI refuses. Adding an optional member is non-breaking, so the input schemas stay at version 1.

| Verb | Required input | Optional input and semantics | Schema / example |
| --- | --- | --- | --- |
| `folder create` | `path` | None. | [schema](../../schemas/input/v1/folder_create.schema.json) / [example](../../tests/fixtures/cli_input_v1/folder_create.json) |
| `document create` | `item_id`, `path`, `title`, `body` | `metadata`: an object, open; each member sets a project-defined front-matter key, and `null` is refused. | [schema](../../schemas/input/v1/document_create.schema.json) / [example](../../tests/fixtures/cli_input_v1/document_create.json) |
| `document save` | `observation` | `title`, `body`: omitted means unchanged; neither accepts null. `metadata`: an object, open; each member sets a project-defined front-matter key, `null` removes it, and a key left out stays. Send only the keys to change; never fill it from a read. | [schema](../../schemas/input/v1/document_save.schema.json) / [example](../../tests/fixtures/cli_input_v1/document_save.json) |
| `document move` | `observation`, `destination_path`, `destination_observation` | None. | [schema](../../schemas/input/v1/document_move.schema.json) / [example](../../tests/fixtures/cli_input_v1/document_move.json) |
| `document repair` | `path`, `observation`, `source` | None. | [schema](../../schemas/input/v1/document_repair.schema.json) / [example](../../tests/fixtures/cli_input_v1/document_repair.json) |
| `ticket create` | `item_id`, `title`, `type`, `status` | `project`, `team`, `body`, `initials` (not nullable); absent body is empty. `deps`: string array or null, missing/null/[] means none. `parent`: string or null, missing/null means none. `metadata`: an object, open; each member sets a project-defined front-matter key, and `null` is refused. `queue`, `assignee` (strings) and `priority` (an integer from 0 to 2147483647), each optional and not nullable. | [schema](../../schemas/input/v1/ticket_create.schema.json) / [example](../../tests/fixtures/cli_input_v1/ticket_create.json) |
| `ticket save` | `observation` | `title`, `type`, `status`, `body` (not nullable); `project`, `team` string or null. Omitted draft fields unchanged; null clears nullable fields. `deps`: string array or null, omitted unchanged, null/[] clears. `parent`: string or null, omitted unchanged, null clears. `metadata`: an object, open; each member sets a project-defined front-matter key, `null` removes it, and a key left out stays. Send only the keys to change; never fill it from a read. `queue`, `priority`, `assignee`: a value or null, omitted unchanged, null clears. | [schema](../../schemas/input/v1/ticket_save.schema.json) / [example](../../tests/fixtures/cli_input_v1/ticket_save.json) |
| `ticket repair` | `path`, `observation`, `source` | None. | [schema](../../schemas/input/v1/ticket_repair.schema.json) / [example](../../tests/fixtures/cli_input_v1/ticket_repair.json) |
| `ticket slug-assign` | `observation` | `initials` (not nullable). | [schema](../../schemas/input/v1/ticket_slug_assign.schema.json) / [example](../../tests/fixtures/cli_input_v1/ticket_slug_assign.json) |

Only the two repairs are confirmed. All eleven mutations declare C2's
prepare/confirm options; the other nine answer `not_confirmable` to prepare.
Prepare takes no request ID; execution needs one in JSON/noninteractive mode.
The index verbs have no input schema because they refuse input, and the two
authoring reads take flags only.

## C4 collaboration options and input schemas

Amended 2026-10-30 by C4 (decision 9, R-7 and R-9; the C4 design's Input):
the two closed input schemas and example inputs below extend the C2 and C3
input contracts. A malformed ULID inside input is `invalid_input`; a
malformed flag ID is `invalid_id`. No diagnostic holds a body, a source or a
token.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): `comment add` also takes an optional `metadata` object, open, with the rules stated under [Input objects are closed](#c2-mutation-options-and-input-schemas): a key sent is set on the new comment, and `null` is refused because an add removes nothing. The other seven C4 verbs take no `metadata`.

| Verb | Required input | Optional input and semantics | Schema / example |
| --- | --- | --- | --- |
| `comment add` | `comment_id` (canonical ULID), `body` (may be empty) | `parent_id`: string or null; missing or null means a root comment. `created_by`: `Name <email>`, at most 256 bytes: the text ends with `>`, and is split at its first ` <` into the name and the email. Each is non-empty, holds no `<` or `>` and no control character, and has no leading or trailing white space; the email holds an `@`. A Git signature made from them must give both back unchanged. It is written verbatim, once; missing means the effective Git identity, which the checkpoint needs either way. `metadata`: an object, open; each member sets a project-defined front-matter key on the new comment, and `null` is refused. A key Manyhands owns for a comment (`item_id`, `parent_id`, `created_at`, `created_by`, `author`) is refused. It is part of the request, like `body`. | [schema](../../schemas/input/v1/comment_add.schema.json) / [example](../../tests/fixtures/cli_input_v1/comment_add.json) |
| `conflict resolve` | `observation`; `resolutions`, a non-empty array of objects, each with exactly the strings `token` and `source`, one for every conflicted path | None. | [schema](../../schemas/input/v1/conflict_resolve.schema.json) / [example](../../tests/fixtures/cli_input_v1/conflict_resolve.json) |

Only `item republish` and `operation abandon` are confirmed. The other five
C4 mutations answer `not_confirmable` to `--prepare`, and `conflict show`,
a read, refuses `--prepare` as a usage error. The observation and path
tokens are strings, `conflict-v1:` and `conflict-path-v1:` digests,
re-derived from the live conflict on every call and never stored. Each is
valid only while that conflict is unchanged. A duplicate token or an empty
set is `invalid_input`. The `comment add` example runs through the binary;
the `conflict resolve` example is checked against its schema and read as
far as the library's syntax check, since a live token cannot be stored.

## C5 completion options and input schemas

Amended 2026-11-03 by C5 (decision 3; R-2 and R-15; the C5 design's verb
sections; the execution ledger's Tasks 8 and 9 findings). Selectors are
flags and every other mutation value arrives in `--input`, as for C2–C4:

| Verbs | Required | Optional | Refused |
| --- | --- | --- | --- |
| `document promote`, `ticket close`, `ticket withdraw-closure` | `--repo`, `--id` | `--request-id`, `--prepare`, `--confirm` | `--input` |
| `context cleanup` | `--repo`, `--id` | `--request-id`, `--prepare`, `--confirm` | `--input` (the item's kind is the library's to find, so there is no `--kind`) |
| `context materialize` | `--repo`, `--id` | `--request-id`, `--prepare`, `--confirm` | `--input`, `--kind` (the kind is that of the one local branch that exists; `--prepare` and `--confirm` answer `not_confirmable`) |
| `poll once` | `--repo` | `--retire-completed` (default false), `--request-id`, `--prepare`, `--confirm` | `--input` |
| `poll pause`, `poll resume` | `--repo` | `--request-id`, `--prepare`, `--confirm` | `--input` |
| `poll configure` | `--repo`, `--input` | `--request-id`, `--prepare`, `--confirm` | — |
| `context observe-local` | `--repo`, `--id` | — | `--input`, `--request-id`, `--prepare`, `--confirm` |
| `context show-local` | `--repo`, `--operation-id` | `--token` (with `--json` only) | `--input`, `--request-id`, `--prepare`, `--confirm` |
| `context sync-local` | `--repo`, `--id`, `--input` | `--request-id`, `--prepare`, `--confirm` | — |
| `context resolve-local` | `--repo`, `--operation-id`, `--input` | `--request-id`, `--prepare`, `--confirm` | — |
| `remote history` | `--repo` | — | `--input`, `--request-id`, `--prepare`, `--confirm` |
| `item resolve-history` | `--repo`, `--id`, `--as` | `--request-id`, `--prepare`, `--confirm` | `--input` |
| `remote resolve-history` | `--repo` | `--request-id`, `--prepare`, `--confirm` | `--input` |

Amended 2026-11-07 by vh-hyksw: the three repair verbs join these rows. `remote history` is an unlocking read like `host observe`; the other two are confirmed mutations, and `--as` takes `publish` or `release` (the CLI answers `release` with `invalid_input`).

Only `document promote` and `ticket close` are confirmed. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): `ticket withdraw-closure` is confirmed too, so three C5 verbs are. The seven other C5
mutations declare `--prepare` and `--confirm`, as every C2–C4 mutation does,
and answer `not_confirmable`, exit 2, to either. The C5 design's option list
for `poll once` (`--repo`, `--request-id`, `--json`) departs from this: the
shared mode rules read `--prepare` for every mutation, so the catalog lists
both options, and `tests/cli/inventory.rs` reads the catalog as it is.
Execution needs `--request-id` in JSON/noninteractive mode, and prepare takes
none. The two local reads take no request ID and refuse mutation options.

Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): `context cleanup` is confirmed too, so four C5 verbs are: its row above, in the table of options, takes `--prepare` and `--confirm` as `ticket close` does.

| Verb | Required input | Optional input and semantics | Schema / example |
| --- | --- | --- | --- |
| `poll configure` | `interval_seconds`, an integer from 60 to 3600 | None. Out of range is `invalid_input`, and nothing is written. | [schema](../../schemas/input/v1/poll_configure.schema.json) / [example](../../tests/fixtures/cli_input_v1/poll_configure.json) |
| `context sync-local` | `observation`, the string `context observe-local` returned | None. | [schema](../../schemas/input/v1/context_sync_local.schema.json) / [example](../../tests/fixtures/cli_input_v1/context_sync_local.json) |
| `context resolve-local` | `observation`, the string `context show-local` returned; `resolutions`, a non-empty array of objects, each with exactly the strings `token` and `source`, one for every conflicted path | None. | [schema](../../schemas/input/v1/context_resolve_local.schema.json) / [example](../../tests/fixtures/cli_input_v1/context_resolve_local.json) |

The tokens are the library's, tamper-checked and never stored; no diagnostic
holds a source or a token. Every other verb takes no input: the inventory
test lists them, and holds each input-taking verb to exactly one closed
schema and one example that it accepts.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): no C5 verb takes `metadata`. "Closed" means every object but the `metadata` member that five other verbs' schemas hold open (see [Input objects are closed](#c2-mutation-options-and-input-schemas)).

## Completed-context retirement

**Delivered contract amendment, 2026-11-06.** Authority is the existing
[Cycle](../Cycles/wave-03-completed-context-retirement.md) D1–D14 (2026-11-04)
and D15 (2026-11-06), not a new design approval. Source audit base
`76a852a7d5d4fcd757a95451601cdbb407b99bcc`: ordinary binding/preserving recovery
approved through `989a5807`, live producer through `c514d160`, CLI/acceptance
through `37b64d17`. Task 8 final gates/whole-feature review are still owed.

### Invocation and proof boundary

```text
manyhands-cli context retire --repo <root> --kind <ticket|document> --id <ULID>
    [--request-id <ULID>] [--json] [--non-interactive]
manyhands-cli poll once --repo <root> --retire-completed
    [--request-id <ULID>] [--json] [--non-interactive]
```

`context retire` requires the explicit kind and canonical full item ID, not a
slug, path or inferred current item. No `--input`, force, context selector,
source, observation token or caller-supplied receipt is accepted. Common
mutation `--prepare` and `--confirm` are declared but answer `not_confirmable`,
exit **2**, not a usage error (ordinary flag/ID/mode validation still applies).
Execution is the new deliberate consent; JSON/noninteractive execution requires
`--request-id`. Interactive execution may allocate and print it as usual. The
selected-key session, transport initialization, ordinary mutation driver,
bounded-retry rule and safe-point Ctrl-C window apply; no implicit host approval
or identity prompt is added.

For a present/branch-only context, retirement requires fresh authenticated
complete Fetch evidence of a previously Fetch-known remote context now absent,
valid same-ID completion on **committed local primary**, positive content proof,
and independent cleanliness/identity/lifetime checks. Standalone observation is
read-only, adds a round trip even after a poll, and does not fetch objects or
update primary. `closed`/`promoted` are evidence labels, not force permission.
The [Git workflow](git-workflow-and-conflict-recovery.md#explicit-peer-context-retirement)
owns ancestry/folded proof, the narrow open-ticket closure-field exception,
cleanliness, nonce and current-observation/configuration guards. Unknown history,
mere document presence, closure alone, unmatched work or ambiguous state cannot
authorize removal. No remote ref deletion, push, checkpoint, implicit merge,
canonical source or draft change is allowed. `context release` and its existing
desktop navigation/discard consumers are unchanged.

The optional poll flag defaults to **false**. The library uses
`Mutation::PollOnceRetiring(PollOnceInput { root })` under the same `poll once`
command with an added `retire_completed=true` digest field; ordinary
`Mutation::PollOnce`, its root-only input/digest and domain
`PollPublicationRemoteRequest` are unchanged. Changing mode under an already
bound request is `request_mismatch`, normally exit **2**, never renewed consent.
Only the original uninterrupted eligible live opted-in pass supplies the private
initial Fetch input to its children. One authoritative provenance is shared,
with **no per-child observation O** on this route. This does not mean one total
SSH connection: current Fetch authentication/reconnect costs two upload-pack
commands for default polling and for the measured two-child opted-in pass.

### Closed output data

All fields listed below are **required**, including nullable fields; each object
is closed (`additionalProperties: false`). IDs/OIDs/timestamps are strings.
Schemas are separate roots, not `oneOf`, optional old fields or an extension of
the test schema interpreter. Ordinary stored untagged poll results stay valid.

| Delivered Rust DTO / schema under `schemas/v1/` | Complete serialized fields |
| --- | --- |
| `ContextRetirementMutationDto` / [context_retirement_mutation](../../schemas/v1/context_retirement_mutation.schema.json) | `type: "context_retirement"`; `kind: document\|ticket`; strings `item_id`, `operation_id`; `state: retired\|already_absent\|refused\|pending\|preserved`; registered `code`; `worktree_removal`, `branch_removal`: `none\|possible\|observed`; boolean `materialization_settled`. |
| `ContextCleanupMutationDto` / [context_cleanup_mutation](../../schemas/v1/context_cleanup_mutation.schema.json) (amended 2026-11-28 by Wave 06 Cycle 05, vh-ssepw) | `type: "context_cleanup"`; `kind: document\|ticket`; strings `item_id`, `operation_id`; nullable `remote_branch: deleted\|absent\|none`; nullable `pending: cancelled\|recovery_required\|configuration_changed\|busy\|poll_yielding`; nullable `configuration`, the closed object `{remote, primary_branch}` of two nullable strings, which is set exactly when `pending` is `configuration_changed`. Its preview is [context_cleanup_preview](../../schemas/v1/context_cleanup_preview.schema.json), with the tag `context_cleanup_preview` in its details. |
| Existing `PollMutationDto` / [poll_mutation](../../schemas/v1/poll_mutation.schema.json) | **Untagged, five fields, and six since Wave 06 Cycle 05 (amended 2026-11-28, vh-ssepw):** string `operation_id`; `completion: completed\|interrupted\|cancelled`; string `completed_at`; nullable string `next_eligible_at`; `targets` array; and `merged` array, required, which an answer stored with five fields decodes with empty. Each target has five **required-nullable** fields (`target`, `kind`, `item_id`, `before_oid`, `after_oid`) plus the **required, non-null** `disposition` enum (existing values plus `closed`, `promoted`, `merged`, `unheld`). Each `merged` entry is a closed object of five required fields: `kind: document\|ticket`, strings `item_id` and `merged_at`, `made_ready` (an array of `{id, slug}` with a nullable `slug`, or null for a document) and `made_ready_state` (`current\|index_pending`, or null for a document). |
| `PollRetirementMutationDto` / [poll_retirement_mutation](../../schemas/v1/poll_retirement_mutation.schema.json) | `type: "poll_retirement"`; `poll`: the complete ordinary untagged DTO above (the six-field form, and a record stored before this Cycle, with a five-field `poll`, still decodes); `completion: completed\|stopped`; nullable registered `stop_code`; `retirements` array. |
| `PollRetirementItemDto` (closed object in that root) | `kind`; strings `item_id`, `request_id`; nullable string `operation_id`; `state: retired\|already_absent\|refused\|pending\|not_reached\|preserved`; nullable registered `code`; nullable `debt: cleanup\|discovery\|admission`; nullable complete `result`: the `context_retirement` DTO above. |
| `PollFailureDto` / [poll_failure](../../schemas/v1/poll_failure.schema.json) (added by vh-wfhnd) | `type: "poll_failure"`; `error_kind`, the snake-case name of the library's `SshTransportErrorKind`: one of `configuration_invalid`, `publication_remote_missing`, `username_required`, `no_selected_key`, `key_missing`, `key_unreadable`, `key_source_changed`, `selection_changed`, `endpoint_changed`, `key_invalid_or_unsupported`, `key_rejected`, `unlock_cancelled`, `provider_unavailable`, `unlock_failed`, `host_approval_required`, `host_replacement_required`, `host_trust_changed`, `host_verification_unavailable`, `registry_unavailable`, `runtime_uninitialized`, `transport_unavailable`, `remote_unavailable`, `push_rejected`, `protocol_failure`. A closed object of two keys. |

A completed retirement report has null `stop_code` and no pending/not-reached
entry. A not-reached entry retains its reserved request ID, but operation, code,
debt and result are null: reservation is not acceptance. A pre-acceptance settled
refusal may have a code without an operation/result; an accepted pending entry
has its exact ordinary request/operation, code, debt and result. Nested results
must agree with their outer target/operation/state/code. Missing, mixed, unknown
or contradictory stored shapes are not permission to reconstruct authority.

Preselection failures may have null data. A live host-stopped opted-in poll may
instead return the existing [synchronization_mutation](../../schemas/v1/synchronization_mutation.schema.json)
host root (`SynchronizationMutationDto`); that is valid `poll once` output, not
a fabricated `poll_retirement` shape. The live error retains its precise code
and sanitized `host.approve`/`host.replace` route, including fingerprint data
where supplied, and replay preserves that original answer. Coarse remote-journal
categories are only a fallback when the original boundary answer was genuinely
lost, not a replacement for an available precise live result. No host is approved
by retirement itself. If standalone output has no host details, `host observe`
provides the explicit trust workflow; correcting a Final stop requires a new
retirement request.

Amended 2026-12-27 by vh-wfhnd: a `poll once` that stopped on a transport
error of any other kind than the two host kinds above, or of a host kind with
no host to report, answers its code with the data `poll_failure`
(`{ type: "poll_failure", error_kind }`), so that a client tells causes that
share a code apart without reading the message: `host_verification_unavailable`
from other `recovery_required` causes, `protocol_failure` and
`runtime_uninitialized` from other `internal_error` causes. It carries no
message, path, host or remote location. The stop is final as before, a replay
answers the same data, and a record stored before this change replays with
null data. This holds for the setup poll too. A retiring poll (`--retire-completed`) that has its retirement report keeps that report as its data, which names the stop's code, and not this shape.
No other command's data changes.

`none` means no owned removal is established, not that a resource is present.
`possible` means the effect boundary may have run; `observed` records the proven
owned removal. Neither `already_absent` nor fresh branch-only execution invents
a worktree removal. `materialization_settled` describes exact old intent/absence
bookkeeping, not discovery freshness: it may be true while discovery is pending,
or false in a preserved result whose discovery has settled. Consume only the
captured completed old intent M, never a new/foreign one or current tracking/
observation state.

For retirement results the generic write, checkpoint, integration, publication
and cleanup effects remain `not_requested`, and `commit_oid` null. The detailed
removal flags carry cleanup evidence; non-`none` removal sets the boundary's
`local_change`, so subsequent failure is partial/exit 4. Discovery alone is
`current`, `pending` or `not_requested` as actually established. In particular,
nested `poll.completion=completed` can describe a failed terminal poll; deriving
discovery `current` after a lost boundary copy requires the exact original P's
durable successful phase **and** outcome, not that wire field alone.
`ContextBranchReleased`, `ContextRetirementAbsent` and
`ContextRetirementPreserved` are noncheckpoint authoritative local steps; the
last two distinguish an initial absence and preserving-only authority from an
owned branch release.

### Request finality, numeric exits and current recovery

`R_s/S` denotes a standalone request/local operation; `R/P` the pass request/
ordinary remote poll; `R_i/K_i` each independent ordinary `context retire`
request/local operation. **Final** is an immutable settled request, not a claim
that every resource was removed. **Owed** retains that item's actual unfinished
work. Current request-attempt F2, local executor epoch, index epoch and source
remote P/epoch are distinct fences; no matching item ID or parent receipt can
substitute for them. No new result code, exit class or recovery-action kind is
introduced.

| Delivered phase/result | Code and numeric exit | Request standing / permitted way on |
| --- | --- | --- |
| Invalid flags, kind, ID, input or changed bound mode/target | `usage_error`, `invalid_id`, `invalid_input`, `not_confirmable`, `request_mismatch`: **2** before effects | No new removal authority; preserve an existing bound request. Generic partial/cancel precedence still applies. |
| Settled before-effect proof/identity/dirty/history refusal | `external_change`, `worktree_not_clean` or `recovery_required`: **3** | Final R_s/R_i; stable refused replay, inspect/repair and use a **new** explicit request. Closure labels do not override refusal. |
| No-effect configuration/key/unlock/host stop | `publication_remote_required`, `no_selected_key`, `key_unavailable`, `key_rejected`, `unlock_required`, `unlock_failed`, `host_approval_required`, `host_replacement_required`, `publication_off`: **3**; `invalid_remote`: **2** | Settled Final retirement or failed P (a `publication_off` refusal records no request, so there is nothing to settle: it is answered again, and a request accepted before the registration was made off is ended at its re-entry); close/fence the owned no-effect observer, correct the prerequisite and make a new request. Use supplied sanitized trust route, not implicit approval. |
| No-effect network stop / unexpected error | `transport_unavailable`, `remote_unavailable`: **5**; `internal_error`: **1** | A settled Final stop replays; correction needs a new request. A read/storage failure that prevents settlement retains the actual obligation and current recovery instead of asserting Final. |
| Retryable live exclusion before ordinary local claim | `busy`, `poll_yielding`: **5** | Where Accepted/Owed, retry the **same exact bound input/request**; no new target/configuration or old-pass loop authority. |
| Standalone or child cancellation before removal | `cancelled`: **130** | Settle owned no-effect work as Final; new request for new retirement. |
| Owned retirement and discovery settled | `ok`: **0**, state `retired` | Final ordinary request; completed replay never observes, selects or deletes a recreated context. |
| Initial B/W/admin all absent and discovery settled | `already_applied`: **0**, state `already_absent` | Final; both removal flags `none`, no network needed, no invented owned deletion. |
| Possible/observed partial cleanup, changed authority after removal | `recovery_required` or other failure after removal: **4**; cancellation: **130** | Owed R_s/R_i only. Original-request retry may continue only with ordinary proof/lifetime authority; otherwise inspect then confirmed preserving abandon of **S/K_i**. No rollback or surviving tokenless branch deletion across restart. |
| All owned removal/absence M settled, discovery pending | `discovery_pending`: **4** | Owed ordinary item; same request or `operation.resume S/K_i` finishes index only, with no observation/deletion/new intent consumption. |
| Destructive `operation resume S/K_i` | `original_request_required`: **3** | `request.retry` names **R_s/R_i**, never pass R; resume does not reconstruct destructive input. |
| Original poll interrupted before any capture/selection | `recovery_required`: **3**, or **4** if ordinary P has durable local change; `busy`/`poll_yielding`: **5** where applicable | Existing ordinary P request recovery only. It may restart/refetch **before selection**, but a repaired/replayed P cannot mint the original live retirement capability. |
| Original poll refresh pending, or unconfirmed original handoff after crash | `discovery_pending`: **4** | Final no-retirement report once metadata settles; later index repair cannot enable the old loop. New explicit pass required. |
| Live target fully settled refusal | Child's own refusal code/non-success; parent can continue | R_i Final; preserve the durable row. Refusal is not batch-wide failure or a reason to roll back earlier successes. |
| Current child owes cleanup or discovery; or A settled but B/C not reached | Parent `recovery_required`: **3** without retirement removals, **4** with possible/observed removals; `completion=stopped`, `stop_code=recovery_required`. An index-owed child has nested `code=discovery_pending`, `state=pending`, `debt=discovery`; this does **not** change the top-level parent code, while `effects.discovery=pending`. | R may be Final stopped while R_i/K_i stays Owed. Child-only current actions; not-reached IDs cannot be accepted by old R. New explicit pass for remainder. |
| Parent cancellation at safe boundary, including after last child or empty image | `cancelled`: **130** | Stopped immutable report; completed children stay settled and real child debt remains independently Owed. Shared caller token **and** durable parent flag are honored; child-only cancellation does not automatically cancel R. |
| Every selected same-pass success/refusal durable and handoffs settled | Parent `ok`: **0**, `completion=completed` | Completed mixed report, not all-success. Also applies when only final report-copy was lost. A settled prefix with not-reached remainder never qualifies. |
| Confirmed preserving abandonment still indexing/finalizing | `discovery_pending`: **4** | Abandon request remains Owed, preserving-only; retry it or index-only `operation.resume K_i`, never original deletion. |
| Preserving abandonment settled | Abandon request `ok`: **0**; old R_s/R_i `external_change`: **3** with no removal, **4** with possible/observed removal | Old identity retained; stable `preserved` partial/resource receipt, local blocker released only after atomic settlement. Parent report unchanged; later retirement is a new request with fresh proof. |

The general [exit classification](#exit-statuses-and-partial-completion) remains
authoritative: cancellation 130 precedes partial 4, which precedes a code's own
class. Storage/access/root failures keep existing codes and actual standing;
evidence loss is not a fresh selection. Initial absence and M/I-only continuation
never inspect a newly recreated context for deletion. Original standalone Final
replay never reobserves or uses release's run-as-new path.

Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): `context cleanup`'s recoverable answers share the table above's numeric exits and code classes, as `context retire`'s do, but not its standing of a request: the standing of a cleanup is in the table below, where its key, host and transport stops keep the reservation and stay Owed, and are not Final as a retirement's are. They add no result code, exit class or recovery-action kind. It is a confirmed lifecycle verb, so its request is the parent's: a finished request replays its stored answer, and a stopped one stays Owed and is continued by sending the same request again.

| Delivered phase of `context cleanup` | Code and exit | Request standing / permitted way on |
| --- | --- | --- |
| A refusal before the delete: the consent differs, the context or head check fails, the branch is advertised at another tip, or at another tip after the delete | `external_change`: **3** | Final; the record is `abandoned` and its reservation ended; nothing was deleted and the context is kept. A poll and a new prepare follow. |
| The reservation is held by a poll or another synchronization | `busy` or `poll_yielding`, with the exit `item sync` gives each | Nothing held; the record stays at `confirmed`, Owed, and the same request continues. A `busy` that names the holder has that blocker as its data. |
| A transport, key or host stop after the reservation; a delete not seen (`push_rejected`, which is blocked, exit **3**, because nothing durable has changed) | the code `item sync` answers that stop with | Owed, the reservation kept, the same request continues once the cause is gone, and `operation abandon` is available until the delete was observed. |
| `request cancel` or Ctrl-C, honoured at the run's next safe point (before the delete is sent, after it is sent (before or after it is observed), or before a step of the local removal) | `cancelled`: **130** | Owed, the record left at its step; the same request continues from there. A cancellation the run reaches no safe point with is not honoured: a delete that stops for another cause answers its own stop, and one that arrives after the last step's check lets the cleanup finish (`ok`, or `discovery_pending`, exit 4, when its index step is owed). `remote_branch` null means the record is at `confirmed` (nothing deleted) or `remote_deleting` (the branch may already be deleted; the same request observes it), and set means the outcome is stored, `none` included. |
| A configuration fence before the delete was observed | `recovery_required`, offering `repo.inspect` and `operation.abandon` | Owed; the person's `operation abandon` of the operation ends the record and its fenced row. |
| A configuration fence at `remote_deleted` or later, or a local removal that stopped after the delete | `recovery_required`, by the step the record stands at: **3** at `remote_deleted` or `worktree_removing`, **4** at `worktree_removed` or `branch_deleted` | Owed; the same request finishes the local retirement with no connection once the cause is gone (a changed publication remote or primary branch reads `pending` `configuration_changed`); not abandonable. |
| The retirement finished, its index step not | `discovery_pending`: **4** | Owed; the same request finishes it. |
| The retirement finished | `ok`: **0**, `remote_branch` `deleted`, `absent` or `none` | Final; a replay answers the stored outcome and never observes or deletes again. |
| `operation abandon` | `ok`: **0** (see its row) | The record is `abandoned` and the request finished with `external_change`, which the request, sent again, answers. |

### Frozen reports, independent children and preserving escape

The live loop settles each ordinary child and its index handoff before starting
the next. Genuine item cleanup/index/integration debt stops it for repository
exclusion; a settled refusal does not. No aggregate local journal, aggregate
refresh debt, rollback, resumed cursor or completed-child `K_last` abandon handle
exists. Ordinary P remains a poll operation in list/show, not a new cleanup owner.

Before a stopped parent becomes Final, the common lease and one transaction
revoke live starts/effects and persist one immutable cut with exact child
result/debt snapshots and not-reached membership. Replaying a selected/cut parent
only settles/copies that report; it NEVER observes again, reselects, accepts a
reserved child, resumes cleanup or advances another item. If no cut survived,
first metadata reconciliation creates one from states durably known **then**,
not an invented crash-time snapshot. Only all-selected same-pass settled
outcomes with original eligible handoff and no prior stopped cut may complete
after loss of just the final copy. An existing stopped cut is never upgraded
because a child recovered later. Missing/corrupt pass companions fail closed,
not into a new ordinary P execution.

A reserved but unaccepted R_i is not reached. An accepted R_i **provably never
locally claimed** may settle metadata only, retaining identity, never reconstruct
initial input or select current resources. Missing evidence is not that proof.
That metadata-only settlement is not a legitimately attempted completed-pass
refusal; it does not turn an interrupted pass into mixed success.
A **durably selected original present worktree**, even before Git effects, may
reenter only as ordinary R_i with fresh O/proof and exact original nonce/lifetime
where permitted. Owned all-absence continues exact M/index work; authoritative
I-only work requires no new advertisement. A surviving branch without lifetime
proof refuses across restart (R-7). These routes finish **one item**, never R's
next target. The old report's handles inspect current child state without
rewriting historical data.

For real pending retirement debt, `operation abandon --prepare` uses the existing
confirmation workflow with required-nullable
`OperationAbandonPreviewDto.retirement` (wire `data.details.retirement` in
[operation_abandon_preview](../../schemas/v1/operation_abandon_preview.schema.json)).
It is **null for ordinary old abandonment**. For retirement it is a closed
metadata object requiring: nullable `request_id`; `phase`; integer `owner_epoch`
(≥1), `index_owner_epoch` (≥0); both removal flags; booleans `worktree_retained`,
`branch_retained`, `index_pending`. Retained means present **or not safely known
absent**, not removal authority. The preview names the existing operation/target
and binds the current state/epochs/resources; changed preview is
`external_change`. It includes no file bodies and promises no `request_released`
effect for retirement.

Confirmation fences the old executor and its exact bound read-only observer,
preserves every remaining resource and retains the old R_s/R_i mapping. Only
local discovery settlement follows; receipt, abandoned journal, old request's
`external_change` result and exact holder release Z finalize atomically **before
unblocking**. Index/finalizer failure stays Owed and preserving-only. Live index
owners, held effects or unrelated reservations refuse/busy rather than being
stolen. No further deletion or new remote/generation rebinding is allowed.
CLI and the existing generic desktop abandonment confirmation display this
metadata; it is **not** a desktop Retire action or navigation change.

Human retirement output names per-target state, removal evidence and exact
request/operation handles. It labels the poll report `as-of-pass` separately from
current recovery. Follow the envelope's **actual ordered actions**, including
retry/inspection before a later preserving escape when supplied. Operation lines
use each action's `operation_id` and established action/scope root, not frozen
parent/child IDs or an invocation-root guess. Abandon guidance starts with
`--prepare`, not an unconfirmed deletion command. JSON is the unchanged single
boundary envelope. The [index-pending fixture](../../tests/fixtures/cli_v1/context_retire_index_pending.json)
pins `[operation.resume, repo.inspect, operation.abandon]`; the
[stopped report](../../tests/fixtures/cli_v1/poll_once_retirement_stopped_text.txt)
pins a Final no-key stop without an invented parent resume/abandon.

The [execution ledger](../plans/2026-11-04-completed-context-retirement-execution.md)
retains exact local/CLI and one new authenticated SSH case evidence at actual
SHAs. No final tiers, whole-feature approval, native Windows/macOS execution,
real-profile repair or real-context retirement is claimed by this amendment.
D6's explicit desktop/editor/draft/keyboard/recovery journeys, latest-copy read
precedence and the separate remote-branch-deletion gap remain downstream.

## Observations, request identity and retries

Show/inspect returns an opaque observation token representing the exact source,
destination and relevant context state. A token is an optimistic concurrency
precondition, not authentication. Writes require it for existing resources;
creation explicitly expects absence. Stale observations produce
`external_change`, preserving input and canonical state. There is no `--force`
override. Caller-provided source/body never enters operation diagnostics.
Explicit retirement is not a caller-token write: its guarded service obtains
the fresh observation/proof itself, or consumes only the original live pass's
sealed initial input as specified above.

Every mutating execution has a request ULID. JSON/noninteractive mutation
requires caller-supplied `--request-id`; human interactive mode may allocate one
and prints it before work begins. Reusing a request ID requires the same
repository, command, target and semantic input. The adapter records non-secret
intent identity and completed effects, not raw body/credentials. For body-bearing
requests it records a content digest sufficient to reject altered replay.
Key-generation replay compares non-secret intent and owned-key creation state;
it MUST NOT persist a passphrase or a passphrase-derived digest.

The same request after partial completion returns existing effects and resumes
only eligible remaining work. Reusing it with different input is a conflict,
never a new operation. Comment and item IDs also remain fixed across retries.

Amended 2026-10-24 by C3: after cache loss C3 uses F2's specific codes, as
recorded in its [Departures from the RFCs](../plans/2026-10-08-wave-03-foundation-02-replay-confirmation-and-bridges-design.md#departures-from-the-rfcs):
`repository_not_registered` before rebuild; afterwards `external_change` for
intended content written but not committed, `confirmation_not_found` for lost
confirmation (with `request.prepare`), and `already_applied`/`noop` for the
proved committed end state. Committed saves with unchanged intended content
make no second checkpoint after rebuild. A missing-registration fill read
offers no recovery, while the full-field save offers `index.rebuild` (decision
7). Whole-file corruption yields `index_unavailable` with `index.rebuild`;
partial-page damage remains the known library limit `01M4PB82G07RZSQMNJZN672S3W`.
No indefinite exactly-once guarantee follows from a rebuildable database.
`operation resume` may need original input and cannot reconstruct an unsaved
body from a record; it remains a C4 command.

Amended 2026-10-20 by C2: only `execute` is automatically retried, and only
when **(code is `busy` OR outcome is `partial`) AND the first recovery action
is `request.retry` naming this request**. At most three further attempts follow
100, 200 and 400 ms delays. Each uses the same command, target, input, request
ID and confirmation as the preceding attempt, with no repeated consent or
identity prompt. Stop at the first nonqualifying answer; return the last
envelope unchanged. Human retries emit `progress: retrying` to stderr.
Prepare, host observe and request show/cancel are never automatically retried;
neither is `transport_unavailable` merely because it offers a retry action.
One invocation keeps one credential session across its bounded retries.

Protected key generation is excluded from automatic retry because its secret
is moved into the first call. On a later invocation (R-19), an interactive
retry asks for the passphrase again even for a finished request; if files were
already written, the library registers them without using the new answer.
A noninteractive retry is CLI-built `unlock_required`, without a library
execute call. `request show` exposes the stored result of a finished request.

### Save patch and replay limits

Amended 2026-10-24 by C3 (decisions 2, 5 and 7): `document save` and
`ticket save` accept patches over complete library drafts. Only when a draft
field is omitted, the CLI resolves the repository and calls `show_item` once
per invocation, after request-ID/input parsing and before the mutation driver.
Documents fill `title`/`body`; tickets fill `title`/`type`/`status`/`body`/
`project`/`team`. Omitted fields take the current value; null clears nullable
`project`/`team`. With every draft field present there is no fill read.
`deps`/`parent` are never filled: omitted relationships go to the library as
unchanged, null clears, and an empty deps array also clears.

The caller's observation passes through unchanged; the CLI neither replaces
nor compares it with the fill read's token. Bounded retries reuse the same
filled draft. A failed fill read retains its code, scope and recovery actions
under the save command, with the parsed/allocated request ID and every effect
`not_requested`. Wrong-kind or unfillable item DTOs produce item-scoped
`item_not_found`, as C1 show does; see [CLI-built refusals](#cli-built-refusals-r-6).

On a later invocation omitted fields are recomputed. After a successful save,
a third-party change to an omitted field makes a retry `request_mismatch`,
without repeating effects; `request show` still returns the stored result.
The fill read precedes replay: if it now fails, the save returns that read
failure rather than the finished result, which remains available through
`request show`.

An interrupted save's same-request omitted-field retry completes discovery
without a second commit while the file still holds its intended bytes. If an
omitted field is edited meanwhile, that retry gives `request_mismatch`; sending
all original fields gives `external_change`. Both preserve the accepted record
and completed effects (partial/exit 4). C3 recovery requires restoring the bytes
the request committed; otherwise it awaits C4's `operation abandon`. The
pending operation fences requests reaching a new domain operation with
`recovery_required`, not early binding no-ops/refusals or finished replay.

Unknown metadata values and body bytes are preserved; front matter is
re-emitted in canonical style when rewritten. Saving a hand-written document
can checkpoint normalization. For either save verb, no-op requires intended
content already committed (HEAD-equal); equal uncommitted ticket values may
skip a rewrite yet still checkpoint. A current-token no-change save can
provision an editing context even without adding a commit.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): `metadata` is a patch the library applies to the item's project-defined keys, key by key, and the CLI never fills it from a read: an omitted `metadata` changes no key, and a save whose only change is `metadata` still reads the item for the draft fields it omits, as any save without them does. It is part of the request. The same request ID with a different `metadata`, after the first was accepted, is `request_mismatch`; a request recorded by 0.2.2, which had none, replays as before. A patch that changes nothing, sent with a save that changes nothing else, is `already_applied`. With a stale observation, a file already as the patch intends and committed is `already_applied`, and a file in which another writer changed a key the patch names is `external_change`. A caller sends only the keys it changes and never sends back a whole `unknown_metadata` that a read returned: a read reports a value that JSON cannot hold (a YAML tag, a number that is not finite) as `null`, and a `null` in `metadata` removes the key, so sending it back would delete a value the caller never meant to touch.

## Consent and noninteractive input

Terminal mode may prompt for missing identity, passphrase, host approval and
lifecycle consent. `--json`, `--non-interactive`, or absence of a controlling
terminal disables all prompts. A JSON command that needs a secret returns
`unlock_required`; it does not read stdin again or fall back to a key agent.
For protected keys, interactive one-shot commands unlock for that invocation.
No pipe/argument/environment secret channel or desktop unlock sharing is
included. There is no resident CLI credential session.

Amended 2026-12-08 by Wave 07 Cycle 06 (vh-eqzn3; the Cycle document's K-5, K-10 and decision 11, and the Cycle's design D-2): the sentences above that `--json` disables all prompts and that there is no resident CLI credential session are read of every command except `factory setup` and `factory run`. These two ask on the terminal device even with `--json`, since their prompts never go to standard output, and only `--non-interactive`, or the absence of a controlling terminal, turns their prompts off, so that a protected key could be used and setup could be answered with `--json`. `factory setup` asks for the host's consent and the CI rule's consent, and for the key's passphrase at the first step that uses the key, which is the observation of the first repository's host whether or not it is pinned already (so on a run that finds every host pinned it is asked then, not at the poll), and keeps it for the rest of that run; a run that reaches no host step asks nothing. `factory run` asks for a protected key's passphrase at most once, during its first tick, and keeps it in memory for the life of the process, a resident credential session for that one command; after that tick a poll that would need it answers `unlock_required`, which stops the dispatcher. With an ssh-agent that holds the key nothing is asked. A consent that cannot be asked is not a failure of the person: the host's answers `host_approval_required` and the CI rule's answers `confirmation_required`, each leaving the repository waiting. The passphrase is still never read from an argument, an environment variable, a file or redirected standard input.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-7 and decision 13, and the Cycle's design D-4): the amendment above reads the sentences that `--json` disables all prompts of every command except `factory setup` and `factory run`; `factory login` is a third. It asks on the terminal device even with `--json` (the CLI's `asks_under_json` names `setup`, `run` and `login`), since its prompts, the sign-in program's own and the token's, never go to standard output, and only `--non-interactive`, or the absence of a terminal, turns them off, in which case `factory login` answers `usage_error`, as its row says. It keeps no resident credential session and asks for no key's passphrase.

Amended 2026-10-20 by C2: interactive mode means human output, no
`--non-interactive`, and an available controlling terminal. All prompt I/O is
on that terminal device, never stdin/stdout/stderr, so piped `--input -` and
terminal prompts coexist. A new passphrase is masked and entered twice, with
at most three attempts; exhaustion is `invalid_input`.

For an interactive confirmed command without explicit `--prepare`/`--confirm`:
prepare, display the preview on the terminal, ask `Proceed? [y/N]`, then execute
with that confirmation only for `y`/`yes` (case-insensitive). A supplied request
ID whose record already exists goes directly to execute without re-preview or
consent; any lookup failure except `request_not_found` is returned unchanged.
Unconfirmed commands execute directly. Explicit prepare/confirm never prompt
for consent or identity; confirmed execution can still prompt to unlock.

Create/enable with no input identity may ask for name/email only after prepare
answers `identity_required`, then prepare again using the supplied identity.
**Owner clarification, 2026-10-22:** every later invocation of that request,
including an interactive retry, must provide the same identity in `--input`.
Existing-record retries never reconstruct or prompt for it; the library decides
replay or mismatch. Bounded retries within the original invocation reuse it.
The CLI's note explains this without printing identity values. Library preview
and result data retain their non-secret fields unchanged; CLI-written diagnostics
never echo input values (except the escaped non-secret label in a new-passphrase
prompt). Interactive execution without an ID allocates one and writes
`request: <ULID>` immediately to stderr before library work.

Two-phase confirmation makes automation explicit:

1. Run the exact action with `--prepare` to get a non-secret confirmation ID and
   effect summary. It performs only prerequisite observation and permitted
   application-local bookkeeping; it does not save, push, merge or delete.
2. Resubmit with `--confirm <id>`, the same action/target/input, and a mutation
   request ID. The service rechecks observations before the first effect.

The confirmation binds item/key/repository, branch/ref OIDs, remote selection,
affected paths, intended cleanup and action-specific fields. It expires after
ten minutes if unused. Changed external observations require a new preview.
After acceptance, durable operation consent covers only unchanged remaining
effects; the operation's own completed transitions do not invalidate its retry.
An expired or missing confirmation after cache loss requires a new preview.
No global `--yes` can approve host trust, key deletion or a changed target.

`host approve/replace` bind exact fingerprints separately from lifecycle
consent. Amended 2026-10-20 by C2 (F2 decision 6): trust is persisted only after
the connection re-observes the expected algorithm/fingerprint **and authenticates
with the selected key**. Merely seeing a host key does not store a pin.
Republishing a remotely deleted previously published item branch also requires
an explicit prepare/confirm effect summary; ordinary sync must not recreate it
silently. Previewing arbitrary raw input does not make it valid or authorized.

Amended 2026-10-30 by C4 (decisions 7, 11 and 17): that consent is the
confirmed `item republish --repo <root> --id <ULID>`. Confirmation is fixed
per command, so `item sync` never asks for it, and answers a deleted
published branch with `remote_branch_deleted`. The preview is built from
stored evidence of the deletion, one a fetch recorded or earlier pushes'
evidence classified as deleted, and takes no reservation. It names the
branch, the remote, the last published commit and the local commit, with the
effect `branch_republished`. Confirming pushes exactly that local commit with
an ordinary push, and integrates nothing; the next `item sync` integrates
primary. A local branch that moved, or a remote branch advertised again, is
`external_change`, with nothing pushed, and needs a new preview. A
lifecycle-closed ticket is `ticket_closed`. Without deletion evidence the
preview is a no-op, `already_applied`, and its human output prints
`next: manyhands-cli item sync --repo '<root>' --id <ULID>`, with C2's
caveat to add `--request-id` unless it is run at a terminal. A refused
`item sync` keeps its reservation until that request is cancelled and sent
once more, so a republish meanwhile answers `busy`; its human output then
says so before its retry line.

## JSON v1 and human output

One-shot `--json` writes exactly one UTF-8 JSON object plus newline to stdout
on every handled outcome, including usage/validation errors when `--json` can
be recognized. No progress, ANSI escapes, prompts or logs go to stdout. Fatal
process termination/broken output streams may prevent a final object; clients
must use their request ID to inspect recovery. Human mode is readable prose
plus stable IDs and actionable next steps; its layout is not a parsing API.

Amended 2026-12-08 by Wave 07 Cycle 06 (vh-eqzn3; the Cycle document's K-10 and K-13, and the Cycle's design D-2): `factory run` is the one command that does not write exactly one object. It writes one line for each event, each flushed as it is written, and with `--json` one compact JSON object on each line, each with an `event` and an `at` (RFC 3339, to the clock's full precision) and its own members: `started`, `polled`, `recorded`, `skipped`, `unskipped`, `paused`, `unpaused`, `would_take`, `idle`, `notice`, `error`, `stopping` and `stopped`. In human lines every text value is quoted, with `"` and `\` escaped and control and hidden characters escaped; in JSON lines hidden characters are written as `\u` escapes. Nothing else goes to standard output, and a prompt never does. An answer before `started` is an ordinary envelope, one object on standard output with `--json`, and creates nothing. The data of every such answer is `factory_run` (`code`, `path`, `reason` and the `problems` of `factory.toml`), except for a usage error that the parser gives, such as an unknown option, which carries none. The answers come in this order: `platform_unsupported`; a usage error for more than one of `--dry-run`, `--once` and `--until-idle`; `invalid_path` when no factory directory can be determined; `invalid_configuration` for `factory.toml`; `invalid_path` for the directory and its folders; then at the lock `factory_running` for a lock another process holds and `invalid_path` for a lock path that is no regular file; then `factory_running` for a store that shows a dispatcher running; and last the code of a failing open of the factory's data directory. Every reason it publishes says in plain words what failed and carries no backend or database text. After `started` there is no envelope: the exit status is that of the `stopped` event's code, `ok` for a stop request, an interrupt and a dry run, the key's code for a stop on a key, `invalid_path` for a lost lock and `internal_error` for a store or an output failure (a broken standard output included). `factory status` and `factory stop` follow the envelope contract, and `factory setup` answers with one envelope, whose data is `factory_setup`. Amended 2026-12-11 by the merge of Wave 07 Cycles 06c and 07: the answer order above had `command_unavailable` for `--once` and `--until-idle` between the usage error and `invalid_path`; Cycle 07's host is on main, so that answer is gone, and `sandbox_unavailable` joins the order after `invalid_path` for the directory and its folders (the amendment of 2026-12-10 below).

Amended 2026-12-09 by Wave 07 Cycle 06b (vh-ydygm; the Cycle document's K-14, and the Cycle's design D-5): the events of `factory run` gain six, each with an `event` and an `at` and written as the others are. `run_started` has `worker`, `agent`, `repository`, `ticket` and `run` (a number). `run_ended` has `worker`, `run`, `end` (`exited:<status>`, `failed:<reason>`, `interrupted` or `not_started`) and `outcome` (`published`, `no_change`, `refused`, `parked` or `released`), and is written at every end of a run. `published` has `repository`, `ticket`, `run` and `commits`, a number: how many commits the run's pass published. `flagged` has `repository`, `ticket`, `run`, `rule` (text: the number of the guard's rule, `1` to `7`, or `repository`, `exchange` or `agent`) and `reason`. `parked` has `repository`, `ticket`, `run` and `reason`. `let_go` has `worker`, `repository` and `ticket`. Every reason is a code from a closed list. Nothing prints these events in this release: `factory run` gives the dispatcher no worker host before Cycle 07, so it starts no run.

Amended 2026-12-10 by Wave 07 Cycle 06c (vh-0z35y; the Cycle document's K-8 to K-10, K-12 and K-15, and the Cycle's design D-2): the events of `factory run` gain seven, each with an `event` and an `at` and written as the others are, and its stop reasons gain two. `closed` has `repository`, `ticket` and `run` (a number). `handed_back` has `repository`, `ticket`, `run` and `reason`. `close_stopped` has `repository`, `ticket`, `run` and `code`, the close's answer. `stuck` has `repository`, `ticket`, `run` and `reason`, which is `max_runs` or `no_commits`. `ending_run` has `worker`, `repository`, `ticket`, `run` and `cause`, which is `timed_out` or `stopped`. `backing_off` has `worker`, `reason` (`rate_limited` or `host_failed`) and `until`, a time written as `at` is. `cleared` has `repository`, `ticket`, `request` (a number), `cleared` (the parts the clear run cleared, in the order `flag`, `park`, `stuck` and `run`: a JSON array of texts, and a list in a human line) and `result` (`cleared`, `nothing_to_clear`, `park_unresolved`, `conflict` or the answer code of a write); a request that is finished with no clear run of its own, because nothing was left to clear or an earlier clear covered it, prints one `cleared` event that names the request's first listed repository and has an empty `cleared`. Each event has the members listed and no more. The `end` of `run_ended` gains `timed_out`, `stopped`, `rate_limited` and `failed:cleared` (a run that waited for a person and that a clear ended), and a clear run prints `cleared` where another run prints `run_ended`. The `reason` of `stopping` and `stopped` gains `once` and `idle`, each with the code `ok`, so that the exit status of `factory run` is `ok` for them too, as for a stop request, an interrupt and a dry run, and the dispatcher tells nobody of either. The subjects of `notice` gain `stuck:`, `notify:`, `handback:`, `close:`, `clear:`, `worker:` and `record:`, with the reasons that the Implementation Queues RFC's amendment of this date gives. Every reason is a code from a closed list. Nothing prints these events in this release: `factory run` gives the dispatcher no worker host before Cycle 07, so it starts no run and takes no clear request. Amended 2026-12-11 by the merge of Wave 07 Cycles 06c and 07: Cycle 07 gives `factory run` its host, so that last sentence no longer holds: unless `--dry-run`, the dispatcher runs with the sandbox host, runs are made, the events above are printed, and clear requests are taken and carried out at a later tick (a request is taken only by a dispatcher with a host, and `--dry-run` has none).

Amended 2026-12-10 by Wave 07 Cycle 07 (vh-pwd36; the Cycle document's K-1, K-5, K-12 and K-14, and the Cycle's design D-5): `factory run` is given its host. Unless `--dry-run`, it runs the dispatcher with the sandbox host and the set of harnesses this machine can run, so workers start and the events above are printed: the last sentence of the paragraph above, that nothing prints them in this release, no longer holds. After its checks of the directory and its folders and before the lock, it answers `sandbox_unavailable` (below) when the sandbox's start check fails: the three tools `bwrap`, `pasta` and `ip` found on `PATH`, `nix_daemon` false, `nix_daemon = true` with no daemon socket, or the Nix daemon reporting the operator untrusted, every allowed `sandbox_paths` entry existing, and every check of `factory check` from `sandbox` through `nix_store` passing; the checks run within 60 seconds, after a Nix trust query that is bounded at 10 seconds (made only when `nix_daemon` is true). In the order of answers in the paragraph of 2026-12-08 it comes after `invalid_path` for the directory and its folders and before the lock's answers, and it creates nothing. The answer's data is `factory_run` with `path` null, a `reason` that names only the check that failed in plain words ("`<tool>` was not found on PATH", "the `<check>` check failed", "the operator's home folder could not be found", "the operator's user could not be read"), never a path of the operator's, an address or a line of a tool's own output, and, when `sandbox_paths` is the cause, the `invalid_sandbox_path` problems of `factory.toml`. `--dry-run` builds no host, needs no tool and asks the sandbox nothing, and shows the pauses a run would show, `harness_unavailable` included, which `factory status` shows too: an agent whose harness this machine cannot run, because `factory.toml` defines no such harness or because its program is found in no folder the sandbox mounts, is paused for it. Where Cycle 06c has built `--once` and `--until-idle`, they refuse with `sandbox_unavailable` in the same way and at the same place. **The internal entry.** `manyhands-cli --factory-worker <stage>` (`launch`, `prepare`, `pack` or `probe`) is the worker's side of a sandbox. The CLI looks for exactly that first argument before it parses anything else, so the entry is in no help, catalog or inventory; it writes no envelope, exits with the stage's status (2 for an unknown or missing stage, and for every stage off Linux), and `probe` writes its report as the last line of its standard output. A person can type it, and it does nothing the library does not. Amended 2026-12-11 by the merge of Wave 07 Cycles 06c and 07: Cycle 06c has built `--once` and `--until-idle`, so they refuse with `sandbox_unavailable` in the same way and at the same place.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-5, K-7 and K-11, and the Cycle's design D-4): **the internal entry** gains a stage, and `launch` gains an option. The stages of `manyhands-cli --factory-worker <stage>` are now `launch`, `prepare`, `pack`, `probe` and `login`, and the entry is still in no help, catalog or inventory. `launch <stage> <control> [--secret <name> <file>] [<ip> <address>/<prefix> ...] -- <bwrap> ...` starts one of four stages, `prepare`, `harness`, `login` and `pack`: the addresses to prohibit go to `harness` and `login` only, and `--secret`, which hands the harness a token, to `harness` only (a `--secret` with no name or file, a name that is empty or holds `=`, a `--secret` given to another stage, and addresses given to `prepare` or `pack` are each a usage error, exit 2). With `--secret`, `launch` reads and removes `<file>`, checks that the token is 20 to 4,096 characters, each a letter, a digit, `-`, `_` or `.`, and gives bubblewrap `--setenv <name> <token>` through a pipe of its own, as bubblewrap's `--args`, which must be in the command; a failure writes its marker and exits 125, and no reason it gives holds the token. `login <export-file> <export-count> <export-args>... -- <command>...` runs the sign-in `<command>` on the terminal it inherits and, when it exits 0 and `<export-count>` is not 0, runs the export (the `<export-count>` words after the count) with its standard output in the new private file `<export-file>`; it exits with the command's status (128 plus the signal for one that was killed), or 125 when a step of its own fails, the export included, and writes nothing to standard output; with a usage error it exits 2, as every stage does, and off Linux it exits 2.

Amended 2026-10-18 by C1: human successes write results to stdout; stale,
never-refreshed or incomplete-list notes go to stderr. Human failures write
their message, code and recovery actions to stderr, leaving stdout empty.
JSON always writes one compact envelope and newline to stdout, with empty
stderr. An output write/flush failure, including a broken pipe, exits 1
without a panic or further diagnostic.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): human `ticket show` and `document show` print one line, `Metadata: <key> = <value>`, for each key of the item's `unknown_metadata`, after the `Team:` line and in the byte order of the keys. The key and the value, which is compact JSON, both go through the escaping that every other printed field uses, so no control character reaches the terminal. A refused `metadata` input names its escaped key in human stderr only. The JSON read output, the result codes and the recovery actions do not change, and `comment list` prints no bodies and gets no metadata lines (a comment's metadata is in `comment list --json`).

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): human `ticket show` prints `Queue: <value>`, `Priority: <value>` and `Assignee: <value>` after the `Team:` line, each with `-` when absent, as `Project:` and `Team:` are printed, and then `Worker: <value>` and `Worker since: <time>` only when the ticket has a worker record, all before the `Metadata:` lines and through the escaping of every other printed field. Human `document show` prints none of them. Human list lines do not change.

Amended 2026-10-20 by C2: human progress stages go immediately to stderr once
per stage change; host observe writes `progress: connecting` before its call.
Failed writes of these early lines or the early request-ID note are ignored
so they cannot stop in-flight work (R-9). Prompt write failure cancels the
prompt. The final output write retains C1's exit-1 rule. JSON stderr stays empty.

Amended 2026-10-18 by C1: JSON help and version are success envelopes named
`cli help` and `cli version`, with empty scope and no requested effects.
Help data lists commands, availability, delivering Cycle, summary, repository
rule and options; planned commands have null repository and empty options.
Version data contains `name` and package `version`; `schema_version` remains
in the envelope. Usage errors name the recognized two-word command, or
`cli usage` when no catalog command can be named. The bare invocation is root
help and exits zero.

All envelope fields below are required; nullable fields use JSON null. Version 1
uses strings for IDs/OIDs/timestamps and never encodes an ID as a JSON number.

| Field | Type and allowed values |
| --- | --- |
| `schema_version` | Integer `1`. |
| `command` | Canonical two-word command string. |
| `request_id` | ULID string, or null when none applies, including prepare, ordinary reads/help and pre-dispatch failures; request selectors and post-open refusal retention follow C2 below. |
| `operation_id` | Domain operation ID string or null when no operation began; may be set on a refusal after acceptance (F2, amended 2026-10-20 by C2). |
| `outcome` | `success`, `noop`, `partial`, `blocked`, `cancelled`, `error`. |
| `code` | Stable lower_snake_case result/recovery code; never raw backend error text. |
| `message` | Redacted human explanation, not a machine discriminator. |
| `scope` | Object with nullable `repository`, `item_id`, `branch`, `worktree`, `remote` strings. |
| `effects` | Object defined below; separates completed work from pending work. |
| `data` | Command-specific object, or null when no requested data is available. |
| `recovery` | Array of objects with `action`, nullable `operation_id`, and non-secret structured `arguments`. No shell command strings. |

`effects` always contains: `write` (`not_requested`, `unchanged`, `written`),
`checkpoint` (`not_requested`, `unchanged`, `committed`, `pending`),
`discovery` (`not_requested`, `current`, `pending`), `publication`
(`not_requested`, `published`, `current`, `pending`), `integration`
(`not_requested`, `complete`, `pending`), `cleanup`
(`not_requested`, `complete`, `pending`), and nullable string `commit_oid`.
It describes the operation including effects observed from an earlier attempt.

Amended 2026-11-21 by ticket vh-f3wts (`01M7RDVNZDCCVSMWHDY9503852`; decision 8 of the [fast-writes design](../plans/2026-11-19-fast-writes-design.md)): on a write, `discovery: current` means that the contexts the write changed are indexed, not that the whole repository is. Another item changed outside Manyhands may still read stale, and is picked up by the next refresh, poll or desktop start, as the [index RFC](repository-index-persistence-and-refresh.md#per-context-indexing-amended-2026-11-21) says. On a write's own call, `discovery: pending` means one of the write's own contexts is not indexed yet; the write's other effects stand. A write that still indexes through a refresh of the whole repository (the index RFC lists them) reports `current` only when that refresh completed. A replay is more cautious: a replay of a completed create, save or move of a ticket or document, slug assignment or repair reports `current` only while the contexts its row recorded are indexed and the repository is not marked behind as a whole (`refresh_required`), and otherwise `discovery_pending` with its commit, offering `index.refresh`, so a replay may answer `discovery_pending` where the first call answered `current`. No JSON shape, result code, recovery action or schema version changes.

Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): three result codes join the registry: `setup_pending` (blocked, exit 3, recovery `repo.inspect`, no data), `remote_primary_missing` and `remote_already_set_up` (blocked, exit 3, no recovery action). `setup_unreadable` is a problem code of `repo inspect` and `repo list`, not a result code. The mutation data gains the tagged shapes `setup` (`setup_mutation`), `setup_poll` and `setup_cancel`, the previews `setup_preview` and `setup_cancel_preview`, and the read shapes `repository_setup` and `pull_request`, each a published schema under `schemas/v1/`; a stored answer of a pull-request `repo enable` or `remote select` replays through `setup`. The operation action `cancel_setup` joins the action enums of `operation list`, `operation show` and the operation blockers. No recovery action is added.

Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): one result code joins the registry: `already_closing` (class none, exit 0, outcome `success`, message "The ticket's branch already holds a closure.", no recovery action), appended after `already_applied` in every ordered list. The mutation data gains the tagged shapes `pull_request_closure` (`pull_request_closure_mutation`: the data of a branch record's `ok`, `already_closing`, `already_applied` at step 3, `remote_branch_deleted`, `ticket_closed` and `recovery_required` (publication remote changed or gone) answers, also of an `operation resume` that finished one) and `pull_request_link` (`item sync`'s link); a blocked prepare of the pull-request close or withdraw answers with the existing `lifecycle_blocked` shape, and a child's stop with the synchronization's own data. The preview `pull_request_closure_preview` is a published schema, `PreviewEffect` gains `context_published`, `pull_request_link` and `closure_withdrawn`, appended, and `context_created` is also a new branch's, made from either primary. `LifecycleBlocker` gains `remote_context_unmaterialized`, appended. The read shape `pull_request` (Cycle 02's) is the item's `pull_request`, and the read enums gain `closing` (`closure.state`, `deps[].state`, `parent.state`, the tree line) and `closing_dependency` (the readiness reason). The registry gains the table `pull_request_links` and the rebuilt `ticket_closures` (the index RFC). No operation action is added.

Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): no result code, blocker, verb, recovery action or operation action joins the registry, and the registry gains no table. The mutation data gains the tagged shape `pull_request_promotion` (`pull_request_promotion_mutation.schema.json`: the data of every finished answer of a pull-request `document promote`, and of an `operation resume` that finished one), and the preview details the tagged shape `pull_request_promotion_preview` (`pull_request_promotion_preview.schema.json`); each is a published schema under `schemas/v1/`. A blocked prepare of the pull-request promote answers with the existing `lifecycle_blocked` shape, a prepare of a document the primary holds with `already_applied` and no data, and a child's stop with the synchronization's own data. `pull_request_link` (`item sync`'s link) also carries a document's link, and the read shape `pull_request` is also filled for a document. The `document_promotions` table is rebuilt (the index RFC).

Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): one verb, `context cleanup`, joins the registry and no result code does. The blocker `not_done_on_primary` joins `LifecycleBlocker` and the blocker enums of `lifecycle_blocked`, `lifecycle_mutation`, `pull_request_closure_mutation` and `pull_request_promotion_mutation` (a ticket whose local primary copy has no closure or answers open, or a document of which the local primary holds no copy by its ID). Two problem codes join `problem.schema.json` and `index_problem.schema.json`: `primary_not_checked_out` and `primary_dirty` (see `repo inspect`), read-only and with no recovery action of their own. Two dispositions join the poll's target dispositions, `merged` and `unheld`. No recovery action joins: a stopped cleanup offers the existing `repo.inspect`, `operation.abandon`, `request.retry` and `operation.resume`. The mutation data gains the tagged shape `context_cleanup` (`context_cleanup_mutation.schema.json`: the data of every answer of the verb that is not a blocked prepare, and of an `operation resume` that continued one) and the preview details the tagged shape `context_cleanup_preview` (`context_cleanup_preview.schema.json`); a blocked prepare answers with the existing `lifecycle_blocked` shape. The poll's data gains `merged` (`poll_mutation.schema.json`), `item.schema.json` gains `merged_at` on a ticket's closure and on a document, and the `action` enums of `operation_abandon_preview.schema.json` and `operation_mutation.schema.json` gain `close` and `promote`. The registry gains the table `item_merges`, and its `ticket_closures`, `document_promotions` and `remote_poll_dispositions` tables are rebuilt or upgraded one way (the index RFC).

Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): one result code and one verb join the registry. `publication_off` (blocked, exit 3, outcome `blocked`, message "Publication is off for this registration.", no recovery action), appended after `already_closing` in every ordered list: the answer of every verb the [publication gate](#publication-gate) refuses, with every effect `not_requested` and `data` null. `context materialize` joins the verbs, and answers within the registry's codes. The mutation data reuses `context_mutation` for it. `comment_mutation`'s `publication` gains `not_requested`, and `repository_summary`'s and `repository_inspection`'s `publication` and the preview's `publication` (always present; null unless `--local-only`) join the read and preview shapes. No blocker, recovery action or operation action joins.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr): one result code and ten verbs join the registry. `pull_request_mode` (blocked, exit 3, outcome `blocked`, message "This repository works by pull requests; the command needs a direct repository.", no recovery action), appended after `publication_off` in every ordered list (the `code` enumerations of `envelope.schema.json` and `request.schema.json`, `ResultCode::ALL`, and the audit's lists): the answer of the four definition writes in a repository whose committed configuration is in pull-request mode, with every effect `not_requested` and `data` null. It is given before the request is accepted, from the configuration committed at HEAD, and an accepted request is refused with it again, under the repository lease, when the configuration turned to pull-request mode since, which finishes the request; an invalid or unreadable configuration is not `pull_request_mode`, and the domain step answers `invalid_configuration`. The ten verbs are `agent add`, `agent save`, `agent list`, `agent show`, `agent check`, `queue add`, `queue save`, `queue list`, `queue show` and `factory approve`. The operation action `write_definition` joins the action enums of `operation list`, `operation show`, `operation abandon`'s preview and answer and the operation blockers (`operation.schema.json`, `operation_mutation.schema.json`, `operation_abandon_preview.schema.json` and `blocker.schema.json`), last among the local actions, after `context_sync_local`; the steps of a stopped write are `definition_intent` and `definition_committed`. The mutation data gains the tagged shape `definition_write` (`definition_write.schema.json`: the data of every answer of the four writes that is not a refusal, and of one that found its own commit). The read data are `agent_list`, `agent_show`, `agent_check`, `queue_list`, `queue_show` and `factory_approve` (one schema for the listing and for an approval), with the shared shapes `definition_problem`, `governance`, `factory_waiting_file`, `queue_repository` and `queue_unreadable`, each a published schema under `schemas/v1/`, closed, every member required and a nullable member typed with `null`. The enumerations the schemas pin are the definition problem codes, the governance states (`none`, `governed`, `conflict`, `unreadable`), the approval answers (`recorded`, `waiting`, `unrecorded`, `not_applicable`), `change` (`added` and `changed`, and `removed` in `factory approve`) and `action` (`close`, `notify`). No recovery action or blocker joins, and the registry gains no table: the approvals are a file of the factory directory.

Amended 2026-12-07 by Wave 07 Cycle 06 (vh-eqzn3): two result codes join the registry, both blocked, exit 3, outcome `blocked`, with no recovery action and `data` null unless the verb gives its own, appended after `pull_request_mode` in every ordered list (the `code` enumerations of `envelope.schema.json` and `request.schema.json`, `ResultCode::ALL`, the skills' errors and exit codes reference, and the audit's lists). `platform_unsupported` (message "The factory runs only on Linux in this release.") is the answer of `factory setup` and `factory run` on another system, before anything else is read or written. `factory_running` (message "A factory dispatcher is already running on this machine.") is the answer of `factory setup` and `factory run` when the machine's lock is held, or the factory's store shows a dispatcher running. `factory setup` also answers `confirmation_required`, an existing code, when the CI rule is not confirmed and there is no terminal to ask at; its human answer adds "Run `factory setup` at a terminal to confirm the CI rule". No row joins the recovery tables, the factory's verbs being no verbs of those tables' families, as Cycle 04's are not (the audit's C5 bindings table is unchanged, and `tests/cli/recovery_tables.rs` and `tests/cli/collaboration_exits.rs` count what they counted). The codes are pinned by `src/results_tests.rs` (the class, the exit and the message), `tests/read_contract.rs` (the schema enumerations, against `ResultCode::ALL`), `tests/mutation_contract.rs` (`CODES_NO_FIXTURE_CAN_PRODUCE` and `CODES_NO_MUTATION_GOLDEN_HAS`, each with its reason), and, for `factory_running` and the `confirmation_required` answer, `src/factory/setup_tests.rs`; the CLI's answers are pinned by `tests/cli/factory.rs` and the handler's unit tests in the binary.

Amended 2026-12-10 by Wave 07 Cycle 07 (vh-pwd36; the Cycle's design D-5): one result code joins the registry, with the verb `factory check` that the taxonomy row above and the paragraph of the counts describe. `sandbox_unavailable` (blocked, exit 3, outcome `blocked`, message "The sandbox's tools are missing or cannot start.", no recovery action, `data` null unless the verb gives its own) is appended after `factory_running` in every ordered list (the `code` enumerations of `envelope.schema.json` and `request.schema.json`, `ResultCode::ALL`, the skills' errors and exit codes reference, and the audit's lists). It is the answer of `factory run`, unless `--dry-run`, when the sandbox's start check fails, with `factory_run`'s data, before the lock is taken and with nothing created. `platform_unsupported` is also the answer of `factory check` off Linux, with `factory_run`'s data; `factory check` answers `invalid_path` and `invalid_configuration` as `factory run` does, and otherwise `ok` with `factory_check`'s data (`factory_check.schema.json`, with its golden). Two enumerations grow: the `paused` reasons of `factory_status` gain `harness_unavailable` (twelve reasons in all), and the problem codes that `factory_run`, `factory_setup` and `factory_status` carry for `factory.toml` gain `invalid_sandbox_path` (twenty-one in all). No row joins the recovery tables, `factory check` being in no family of those tables as the factory's other verbs are not. The code is pinned by `src/results_tests.rs` (the class, the exit and the message), `tests/read_contract.rs` (the schema enumerations, against `ResultCode::ALL`, and `factory_check`'s `state`), `tests/mutation_contract.rs` (`CODES_NO_MUTATION_GOLDEN_HAS`, and the data root `factory_check`; the golden `factory_run_sandbox_unavailable` produces the code, so it needs no entry in `CODES_NO_FIXTURE_CAN_PRODUCE`), `tests/cli/factory.rs` and the handler's unit tests in the binary.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-3, K-11 and decision 13, and the Cycle's design D-4): no result code joins the registry, and the codes of the two new verbs are the ones the taxonomy rows give. `sandbox_unavailable`, whose data the amendment of 2026-12-10 gives as `factory_run`'s, is also the answer of `factory login` when the sandbox's tools are missing, and then carries `factory_login` data (`kept` false) and a reason that names the tool that was not found; it does not carry `factory_run`'s data for that verb. For `factory login`, `cancelled` and `unlock_failed` carry `factory_login` data with `kept` false, `busy` and `usage_error` carry none, and `invalid_configuration`, `invalid_path`, `platform_unsupported` and `internal_error` carry `factory_run`'s. For `factory follow`, `ok` carries `factory_follow` data and `usage_error`, `invalid_path` and `internal_error` carry none; it has no `platform_unsupported`, and it reads `factory.toml`, and so answers `invalid_configuration` (with `factory_run`'s data), only with `--worker`. The problem codes that `factory_run`, `factory_setup` and `factory_status` carry for `factory.toml` gain `invalid_pattern` (a `rate_limit_patterns` entry that does not compile, is over 1 KiB, or is one of more than 32) and `invalid_variable` (an `environment` name or value a harness may not have), twenty-three in all after the amendment's twenty-one (`ConfigProblemCode::ALL` and the three schemas' `code` enumerations); a `home_sources`, `rewrite` or `login.files` entry that is not of its form is `invalid_sandbox_path` again. A `home_sources` entry that the machine refuses is no problem of the file and no answer carries it: it makes its harness not runnable, and `factory check` reports the number of entries refused. No row joins the recovery tables, `factory login` and `factory follow` being in no family of those tables. The additions are pinned by `tests/read_contract.rs` (the problem-code enumerations, 23, and `factory_login`'s `kind`), `tests/mutation_contract.rs` (the data roots, 96), `tests/cli/factory.rs` and the handlers' unit tests in the binary.

A recovery `action` is a dotted name from a closed, published registry. An
action carries exactly its registered argument keys, or none when the result
names no repository. Reads use `index.rebuild`, `index.refresh` and
`repo.inspect`, each with the argument `root`. Mutation commands add theirs,
such as `operation.resume`, with the Cycle that delivers them.

Amended 2026-10-30 by C4 (decision 8): C4 adds no recovery action and no
result code. A result that stops on a conflict keeps `recovery_required` and
its recovery actions, and names the conflict in its data as
`conflict: {operation_id, next_action}`, where `next_action` is `resolve` or
`external_repair` and `operation_id` is the synchronization's.
`comment add`, `item sync`, `repo sync`, `conflict resolve` and
`operation resume` carry it. Human output prints a `conflict:` line and
`next: manyhands-cli conflict show --repo '<root>' --operation-id <ULID>`.

Item DTOs include ID, kind, repository-relative path, required and optional
canonical metadata, unknown metadata, body, observation, context/provenance,
conformity problems and content-change timestamp. `show` additionally includes
complete canonical `source`; list omits bodies/source. Malformed entries use
nullable IDs/metadata plus exact path and problem code. Comment DTOs include
ID, item ID, parent ID, depth, author, created timestamp, body and conformity
problems. List `data` is an object with `items` and a boolean `complete`, as in
`{ "items": [...], "complete": true }`; it is never an unversioned top-level
array. `complete` is false when a directory holding the listed kind could not
be fully read, so entries may be missing. Lists read from the index also carry
its state. Read operations intentionally return requested source; mutation
outcomes, errors, polling logs and progress do not echo it.

`comment list` returns one flat list; replies are not nested (product owner,
2026-10-08). `items` is the depth-first flattening of the threads: each root
comment in `created_at` then ID order, immediately followed by its replies in
the same order, each followed by its own; then nonconforming entries in path
order. `depth` is 0 for a root comment and for a nonconforming entry. For
every entry `parent_id` is null exactly when `depth` is 0; otherwise it is the
`id` of the nearest earlier entry one level up. The consumer builds and renders
the tree. A nested chain's JSON depth would exceed default parser limits, and
changing the shape after the CLI ships would be breaking.

Other DTOs expose the table's named non-secret fields, plus problem codes. An
operation's failure code comes from its own closed registry, separate from the
envelope's result codes.

A problem's `guidance` is fixed text chosen by its code, and text stored with a
problem is never serialized (Wave 03 F1). Amended 2026-12-27 by vh-s6y31: for
`context_problem` alone it is fixed text chosen by its code and its reason, a
closed set (`unreadable`, `not_registered`, `misplaced`, `wrong_branch`,
`item_missing`, `operation_pending`, and, amended 2026-12-28 by vh-6pae9, `not_a_folder`
and `no_worktree`); the code stays `context_problem` and no
field is added. A `context_problem` stored without a reason keeps the code's own
guidance.
Command-specific JSON Schemas and golden fixtures MUST be published alongside
the CLI implementation before its Cycle can exit; they must follow this
envelope and specify required/nullable fields for every command. This RFC does
not authorize directly serializing Rust enums as the public API.

Example: a comment checkpoint succeeded but configured publication failed.
Amended 2026-10-30 by C4 (decision 9; R-6, and the Cycle's Review Record):
the example now uses the code `comment add` returns when the server refuses
the push, `push_rejected`, in place of `publication_pending`, which no build
defines, with the data, scope and recovery the build gives. `created_by` is
the comment's author. The record stays accepted, and the same request
publishes without writing again.

```json
{
  "schema_version": 1,
  "command": "comment add",
  "request_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DB",
  "operation_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DC",
  "outcome": "partial",
  "code": "push_rejected",
  "message": "The remote rejected the push.",
  "scope": {
    "repository": "/projects/example",
    "item_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DA",
    "branch": "manyhands/ticket/01K7F6H9J2N4Q6S8V0X2Z4B6DA",
    "worktree": "/projects/example/.manyhands/worktrees/01K7F6H9J2N4Q6S8V0X2Z4B6DA",
    "remote": null
  },
  "effects": {
    "write": "written",
    "checkpoint": "committed",
    "discovery": "current",
    "publication": "pending",
    "integration": "not_requested",
    "cleanup": "not_requested",
    "commit_oid": "0123456789abcdef0123456789abcdef01234567"
  },
  "data": {
    "type": "comment",
    "item_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DA",
    "comment_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DD",
    "parent_id": null,
    "created_by": "Ada Lovelace <ada@example.invalid>",
    "synchronization_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DE",
    "publication": "pending",
    "pending_reason": "synchronization",
    "conflict": null
  },
  "recovery": [{
    "action": "request.retry",
    "operation_id": null,
    "arguments": { "request_id": "01K7F6H9J2N4Q6S8V0X2Z4B6DB" }
  }]
}
```

Amended 2026-10-20 by C2: the version 1 **output** JSON Schemas in `schemas/v1/`
are closed: every object they define sets `additionalProperties: false` and
requires all its properties, except four free-form objects: the envelope's
`data`, `unknown_metadata`, a recovery action's `arguments`, and request show's
stored `result.data` (F2's fourth object). Input schemas live separately and
allow the optional fields described above. The output compatibility rule is
(product owner, 2026-10-08):

- A schema describes exactly what the build that ships it produces.
- Adding a field, an enumeration value or a result or problem code is a
  non-breaking change made in place within version 1. The envelope's outcome
  and effect values are the exception: a client decides what happened from
  them, so any change to those two sets is breaking.
- Consumers MUST ignore fields they do not know and MUST tolerate codes and
  enumeration values they do not know. A client handles an unknown code
  through outcome and exit class, retaining the structured result rather than
  retrying blindly.
- Output from a newer build is therefore not guaranteed to validate against an
  older build's schema. Validate output only against the schemas of the build
  that produced it.
- Removing, renaming or retyping a field, or changing the meaning of an
  existing value, requires a new schema version. So does changing the outcome
  or effect values, or the meaning of a command input.

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): a repeated field flag (`--status`, `--type`, `--project`, `--team`, `--queue`, `--assignee` and `--priority`) now widens the match to any of the values given, where it kept its last value. The rule above says that changing the meaning of a command input requires a new schema version; this change is made in place, as the [Implementation Queues RFC](implementation-queues.md) says, and no version is bumped, because the last-value behaviour was the option parser's default and was never stated in this contract or in a schema. The five fields are required and nullable in `item.schema.json`, since each version 1 output schema requires all its properties.

## Exit statuses and partial completion

Amended 2026-10-18 by C1: `usage_error` covers unknown commands/options,
missing or conflicting inputs and malformed option values. An approved verb
delivered by a later Cycle returns `command_unavailable`; human stderr names
that Cycle. Both are input failures (exit 2), with empty scope, null data,
no recovery actions and their fixed code messages in JSON.
Amended 2026-11-03 by C5 (R-8): no approved verb is planned once C5
delivers, so no command answers `command_unavailable` today. The code stays a
CLI-only code for a later Cycle's planned verb, with an unreachable reason in
the exit tables, and the catalog's test-only planned spec pins its answer.
Amended 2026-12-10 by Wave 07 Cycle 06c (vh-0z35y; the Cycle document's K-12):
`factory run --once` and `--until-idle` answer `command_unavailable` again,
with "arrives with Cycle 07, which gives the factory its worker host", until
Cycle 07 makes them available; `factory status --watch` and `--id` and
`factory stop --now` work, and the rows of `factory run`, `stop` and `status`
say so.
Amended 2026-12-11 by the merge of Wave 07 Cycles 06c and 07: Cycle 07's host
is on main, so `factory run --once` and `--until-idle` run, and answer
`command_unavailable` no longer; no command of the catalog is planned.

### CLI-built refusals (R-6)

Amended 2026-10-20 by C2. For C2 the CLI builds refusals before execute or in
place of a library call; library envelopes pass through unchanged. The codes
are `usage_error`, `command_unavailable`, `invalid_path`, `invalid_input`,
`invalid_id`, `cancelled`, `unlock_required` and `internal_error`. They name
the parsed command (or `cli usage`), have null `operation_id` and `data`, empty
scope, no recovery actions, all effects `not_requested` and null `commit_oid`.
JSON `message` is the fixed result-code message, never input or backend text.

Amended 2026-10-24 by C3 (decisions 5 and 7): save-patch fill failures are an
exception to the empty-scope/no-recovery rule. The read's envelope passes
through under `document save` or `ticket save`, preserving its code, message,
scope and recovery actions and retaining the parsed/allocated request ID;
all effects are `not_requested`. Wrong-kind/unfillable items use item-scoped
`item_not_found`. For a repository the index does not hold, a save omitting
a draft field returns `repository_not_registered`, exit 3, with no recovery
action. A full-field save instead returns `repository_not_enabled`, exit 2,
for a never-enabled root; after cache loss it returns
`repository_not_registered` with `index.rebuild`. This accepted difference
does not add a library code or change the read contract.

**Owner clarification, 2026-10-22:** every pre-dispatch error, including
usage/mode, transport startup and service-opening failures, keeps
`request_id: null` even if argv has a valid ID. IDs are parsed only after the
service opens. A post-open CLI refusal retains a valid parsed or
allocated-and-printed request ID; absent/malformed request IDs remain null.
Checks are request ID, confirmation ID, key ID, input, key-store lookup, then
prompts. Invalid IDs are `invalid_id`; malformed input or three exhausted
identity/new-passphrase attempts are `invalid_input`; protected generation
without a terminal is `unlock_required`; unavailable current-user key-store
location is `internal_error`. No new output code/schema is introduced.

Amended 2026-10-20 by C2: a wrong passphrase currently passes through as
`transport_unavailable`, exit 5, pending defect `01M5E6DYJ6GN7DMW4424TH3V78`
(decision 9). When this invocation supplied a passphrase, human stderr adds
`hint: if the passphrase was wrong, run the command again`. JSON is unchanged,
and no automatic retry sends the wrong answer again. `unlock_failed`, exit 3,
is demonstrated by a server rejecting the key after the right passphrase.

Amended 2026-12-30 by vh-n8e0g (owner decision: give reasons, record no
holders): a `busy` names its blocker in `data.blocker` only when another
operation's row shows one. The repository's write lease and the index's lock
record no holder, so a request held back by one with no operation at work is
answered `busy`, exit 5, with `data.reason` (`busy_reason.schema.json`, an
addition within v1; `data.blocker` keeps its shape): `repository_lease` for a
lease whose holder has no row, answered at once; `index_lock` for the index's
lock, which a request's acceptance and re-entry wait for as a lease is waited
for, naming a live operation in `data.blocker` when one is at work and giving
this reason when none is; `index_unavailable` for a degraded index, which is
not waited for and is not retried by the command line until the index is
rebuilt. `data` is `{"reason": …, "data": …}`: the inner `data` is the
command's own data when its answer has any (a lifecycle's list of blockers, what
a partial answer did) and null when it has none. A preview refused for a lock
gives `{"reason": …, "data": null}`. Human output prints `Reason:` and a `hint:`
saying which lock it was. A lease or lock with no operation is answered with a
reason, not a name.

| Exit | Meaning |
| --- | --- |
| `0` | Requested work complete or documented no-op. Local-only comment/promotion/closure can succeed with publication pending when no remote exists (a registration with publication on; with publication off a comment is `not_requested`, and a close or a promote answers `publication_off`, exit 3). |
| `2` | Command/input/validation error; requested mutation not started. |
| `3` | Action blocked before a requested durable effect: identity, unlock, host/consent requirement, stale observation, conflict or other recovery prerequisite. |
| `4` | Incomplete operation after any durable effect, including checkpoint/index, configured publication or cleanup failure. |
| `5` | Retryable busy/yield/transport failure before any durable effect. |
| `1` | Unexpected internal/I/O failure not otherwise classified. Preserve typed completed effects if known. |
| `130` | User cancellation of a one-shot operation; effects identify any completed work. |

Classification order is cancellation, known partial effects, input error,
required recovery, transient inability, unexpected failure, then success/no-op.
Input validation after an earlier replay's completed effects returns `4`, not
`2`. Explicit sync without a publication remote returns `3`; it did not fulfill
the requested publication action. A normal local save with no sync requested
returns `0`. A successful list may include nonconforming entries; stale or failed
requested refresh is incomplete and must be represented separately.

Amended 2026-12-04 by Wave 07 Cycle 03 (vh-fz92n): the "no remote" lines above mean a registration with publication on. A registration with publication off answers every verb that would reach the remote with `publication_off`, exit 3, and writes nothing, whether or not a remote is configured; its comment returns `0` with publication `not_requested`.

## Conflict and cancellation behavior

**Library-boundary amendment, 2026-10-27,** amended in place on 2026-10-30
by C4 (decisions 19 and 20): `conflict show` and `conflict resolve` are
delivered by C4 for remote synchronizations, as described below. They are no
longer the "future CLI adapter contract" this amendment first named, and
neither is an input schema for the local library operation. The
[closure-recovery gate](../Cycles/wave-03-closure-recovery-gate.md) delivered
production library reads and F2 identities `context sync-local` /
`context resolve-local`, merged at `a372edb`. These identities were absent
from the CLI catalog/dispatch until C5; amended 2026-11-03 by C5 (decision 3),
C5 exposes them with `context observe-local` and `context show-local`, as the
taxonomy rows say. C4's `conflict show` and
`conflict resolve` take remote synchronizations only, and answer a
local-context sync's operation ID with `invalid_input`; since decision 34 they
also take a lifecycle's context child, below. No CLI human-mode
conflict artifact export/edit/import workflow or desktop in-app conflict editor
is supplied by the gate. Existing generic operation/request inspection is not
that workflow.

The actual local API observes committed **local primary** into an existing context,
with no fetch/push or primary mutation. It uses top-level observations and opaque
`{token, source}` submissions, not caller-chosen writable paths. Explicit content
reads return nullable `base`, `local`, `incoming` plus `historical`, never mutable
`current` content. Display paths are already escaped presentation strings.
C5/D5 must adapt this local contract deliberately (amended 2026-10-30 by C4,
decision 19, replacing "C4/D5 must adapt this contract"). Amended 2026-11-03
by C5 (decisions 1 and 3): C5 adapted it for the CLI with the four `context`
verbs and delivered the lifecycle bindings; D5 consumes both after C5 merges. C4 delivers the
separate remote-conflict wire bindings, and D5 consumes them through D4;
C5/D5's lifecycle bindings are also downstream. See the
[API audit](../research/wave-03-api-audit.md#closure-recovery-library-amendment-2026-10-27).

Fresh incompatible immutable ticket closures are external-only for the whole set;
that does not promise that choosing either closure externally can resume. Local
preparation refuses a known incompatible pair without a pending owner/effect.
Retries freeze the accepted parents. In the local operation, a partial accepted
resolution must resend the same R request/source when `required_request_id`
names R; it cannot be replaced by a fresh observation or an automatic resume.
The local operation's safe-point cancellation preserves recoverable Accepted
requests, and its abandonment requires artifact-free proof.
Cooperative-writer/backend-ambiguity limits remain as documented in the Git RFC.

Amended 2026-10-30 by C4 (decisions 18 and 20): those resend, cancellation
and abandonment rules are the local operation's. For a remote
synchronization:
- a new `conflict resolve` request may supersede an attempt that has only
  written paths, while every path it wrote still holds exactly what it wrote
  (decision 18). With a written path since changed, a new request answers
  `original_request_required`, naming the attempt's request, and so does
  `operation resume`;
- `operation resume` finishes an attempt whose candidate commit is prepared,
  from durable state, with no input;
- a remote cancellation is final: a same-ID retry returns the stored
  `cancelled` result, and a new request completes the work (C4 design fact
  56);
- incompatible closures make the remote set external-only too. An outside
  repair that chooses one closure is not promised to be accepted, and the
  pending remote conflict cannot be abandoned until
  `01M4H33R34Z7C7EEKTY1ZCT950` delivers that.

C4's remote shapes depart from the gate's local ones where the remote
operation needs it (the C4 design's rulings R-9, R-10, R-12 and R-39, The
Next Step, and Conflict Resolution step 4):
- a path token hashes the observation's digest and the path's position in
  the inspection, not the parent operation and a snapshot generation (R-9);
- `conflict show` returns the sides inline, rather than through a separate
  content read, and sets `historical` once an attempt has written paths
  (R-10, R-39);
- `conflict show` takes the repository lease while it reads Git, so it can
  answer `busy`, exit 5, where the gate's reads take no write lease (R-12);
- a missing identity is reported by `identity_required` with
  `repo.identity_set`, not by a `set_identity` next action;
- an external-only set, `incompatible_closures` included, is answered
  `recovery_required` with `next_action: external_repair`, where the gate
  answers `external_change`;
- the request of an unfinished attempt is reported as `request_id`, not
  `required_request_id`, because under decision 18 it is not always the one
  required.

Amended 2026-10-30 by C4 (decisions 8, 12, 13 and 18): this paragraph first
described `conflict resolve` taking an array of `{path, observation, source}`
resolutions, and `operation show` re-observing after an outside repair. As
delivered:

`conflict show --repo <root> --operation-id <ULID>` reads the conflict of a
remote synchronization, named by its own operation ID or a comment's. It
returns the operation, the target and stage, the state, the next step, the
observation, the request of an unfinished attempt, and each path's escaped
display path, token, kind and structure. A path whose kind is an item also
carries its base, local and incoming sides when the library reads them as
UTF-8 text, as `content_available` says. The library withholds them for a
stage mode other than `100644`, a binary blob or non-UTF-8 text, and a
noncanonical path gets none. A side is printed only with `--json`. The
states are `conflict_pending`, `resolution_prepared`, `resolved`,
`repaired`, `repair_refused`, `cancelled` and `complete`, and the next
steps `resolve`, `retry_resolution`, `external_repair`, `resume`,
`synchronize` and `none`. The kinds are `document`, `ticket`, `comment`
and `noncanonical`, and the structures `regular`, `binary`, `executable`,
`symlink`, `rename`, `delete`, `identity_changed` and
`incompatible_closures`. A noncanonical path's structure is the gate's
classifier's reading of the index stages, not a claim about the file's
type: a text code file edited on both sides reads `binary`, and so does an
add/add of a file that is not a canonical item. An add/add of one canonical
item (its base absent) is a canonical conflict (vh-a22w3).

Amended 2026-11-03 by C5 (decision 34): `--operation-id` may also name a
`document promote` or `ticket close` operation, or its context child's own
synchronization. The parent's ID reads and resolves the conflict its context
child holds now, and a request is the same by either ID; the data's
`operation_id` is the child's. A parent with no context child yet is
`invalid_input`, as a synchronization that recorded no conflict is. The
lifecycle's human answer names both verbs by the parent's ID before its own
`next:` lines, when its blockers name the item's context conflicted as well as
`conflict_pending`. Once the child is published, sending the same promote or
close request again finishes it when the resolved context holds what was
confirmed; a resolution or an outside repair that changes the confirmed change
set makes that request answer `external_change`, ending it, and a new prepare
is needed. An external-only conflict is repaired with Git in the context and
the merge committed, then the same request finishes. `request cancel` of that
request stops a resolution's publication, as the holder's does for a
synchronization. After `key select` or `key clear` raises the generation over
the conflict, `conflict resolve` is refused and the request has no CLI way on
(a Known Limit).

Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): `--operation-id` may also name a pull-request `ticket close`, a `ticket withdraw-closure` or a new-branch operation, or the synchronization of either of its children (its context child, or its publication child once that exists). The record's ID reads and resolves the conflict of its current child, and a `conflict resolve` of exactly the publication child passes the record's hold: it publishes that child, and the record's same request then finishes. A conflict that holds two different closures and any other conflicting content stays external repair only.

Amended 2026-12-25 by vh-eq3b1: a `conflict resolve` that fails on the file
system after it has written a path answers `internal_error`, exit 4, with
`write` `written` and no conflict data. Its human output ends with `next:
manyhands-cli conflict show --repo <root> --operation-id <operation>`, naming
the operation the request named; `conflict show` then reads
`retry_resolution`. The JSON envelope carries no such action.

Resolution is set-wide (decision 12): a conflict with any noncanonical or
structural path, or any `incompatible_closures` path, is repaired outside as
a whole, and `conflict resolve` writes nothing of it. `conflict resolve`
takes `{observation, resolutions: [{token, source}]}`, one resolution for
every conflicted path. It validates all resolutions before any write, writes
only owned canonical paths, checkpoints through the domain boundary, and then
publishes the recorded synchronization under the same request. It does not
run external merge tools or accept a blanket "ours/theirs" policy. A changed
observation, or a well-formed token of another conflict, is
`external_change`; a count other than the conflict's paths, or a duplicate
token, is `invalid_input`. The same request finishes an interrupted
resolution with the same commit and no second one (decision 13).
Noncanonical and unsupported structural conflicts remain visible and preserved;
the selected scope is guided external-tool recovery, recorded as W3-04 in the
review register. After an outside repair, `conflict show` reports it as
`repaired`, or `repair_refused` when it is not accepted, and
`operation resume` deliberately continues eligible remaining work. Neither
command stages arbitrary code or treats merely deleting text markers as proof
that a Git conflict is resolved.

`poll once`, `index refresh` and `index rebuild` complete one explicit operation
and exit. They do not install a service, launch a child poller or leave a thread
running after the command completes. `poll status` reports persisted policy and
observed outcomes; it does not discover or control a desktop process. There is
no streaming daemon JSON format; every command follows the single-result
envelope contract. External server/CI scheduling may invoke one-shot commands,
but resident CLI scheduling is outside the MVP, except for `factory run` (see the amendment to the scope of this contract). A possible future daemon is
intended for server-side change watching and automation triggers, not ordinary
user-machine polling; it requires a separate PRD/enhancement design.

Amended 2026-10-20 by C2 (decision 6): before execute, declining consent,
Ctrl-C or EOF at a prompt is CLI-built `cancelled`, exit 130. Only the unused
prepare confirmation can remain, to expire. During a connection's unlock
prompt, Ctrl-C/EOF dismisses the prompt; the library returns `unlock_required`,
exit 3. C2 installs no process-wide Ctrl-C handler and has no safe point after
acceptance. Outside prompts, termination is interruption, not rollback. C4
owns safe-point Ctrl-C cancellation for synchronization.

Amended 2026-10-30 by C4 (decision 14; the C4 design's R-21, R-22 and
R-36):
- **The window.** While `item sync`, `repo sync`, `item republish`,
  `comment add`, `conflict resolve` or `operation resume` runs its library
  call, the CLI installs a process-wide Ctrl-C handler, and removes it when
  the call returns. Amended 2026-11-03 by C5 (decision 8): so do
  `document promote`, `ticket close`, `poll once`, `context sync-local` and
  `context resolve-local`. The three policy verbs have no safe point, and
  their one transaction is not interrupted. Prompts run outside it, except the unlock prompt, which
  reads Ctrl-C in raw mode and still answers `unlock_required`, exit 3.
  On Unix, a process that inherited an ignored `SIGINT` keeps it inside the
  window, as a Windows console handler is not called while Ctrl-C is
  ignored. The Windows handler is first compiled and checked natively after
  merge. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): so does `ticket withdraw-closure`, and `ticket close` in a pull-request repository, which runs the pull-request close inside the same window.
- **The first press** cancels the call, and the library stops at its next
  safe point: `cancelled`, exit 130, even after a durable effect, with
  effects naming what completed. A press during a blocked network call may
  instead answer `transport_unavailable` with its effects intact.
- **One latch per run.** A press that no safe point sees, after the last
  one, leaves the run's own answer, such as `push_rejected`, and stops C2's
  bounded retry, so no retry follows it. Amended 2026-11-03 by C5 (the
  controller's ruling on Task 13a's Review Focus 4): for `document promote`
  and `ticket close`, a press after the last pre-publication safe point whose
  primary push is then refused answers `cancelled`, 130, since the primary
  child reads the cancellation after the failed push, and cancellation comes
  first in the classification order. The same request then publishes.
- **A second press** ends the process: interruption, not rollback, with no
  stored result. The interrupted request stays accepted and keeps its
  reservation, so a new request ID answers `busy` until the same request is
  sent again, which completes the work (known limit
  `01M4R19PC0T6ZPKM39X9DF26HX`).
- **A cancellation is final.** A same-ID retry returns the stored
  `cancelled` result. A new request completes the work: `item sync` or
  `repo sync` for a synchronization and for a comment's or a resolution's
  publication, and a new prepare for `item republish`, whose confirmation
  is spent. Amended 2026-11-03 by C5 (decision 8): **not for `document
  promote` or `ticket close`.** Their `cancelled` answer, exit 130, leaves
  the lifecycle record unfinished and offers `request.retry`: the same
  request continues it under its operation ID, before or after integration,
  while a new request ID's prepare is held by the unfinished parent
  (decision 33). A child with nothing to lose is let go; a retained conflict
  or a resolution to publish stays (decision 18). `poll once` follows the
  final rule: a new request polls again. `context sync-local` is final as
  the gate's, and a new request with a fresh observation merges;
  `context resolve-local` keeps its request accepted, and the same request
  with the same sources finishes it. Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): **nor for `ticket withdraw-closure`, or for `ticket close` in a pull-request repository**: their `cancelled` answer, exit 130, leaves the record unfinished and offers `request.retry`, and the same request continues it, replacing the cancelled child with a new attempt, while a new request ID's prepare is held by the record.
- **`request cancel`** reaches `comment add`, `item sync`, `repo sync` and
  `item republish` at their next safe point. It does not reach
  `operation resume` or `conflict resolve`, which hold no operation of their
  own; `request cancel` of the synchronization's own request does stop a
  resolve's publication. Amended 2026-11-03 by C5 (decisions 8, 12 and 34):
  it also reaches `document promote`, `ticket close`, `poll once`,
  `context sync-local` and `context resolve-local`. For a lifecycle verb it
  reaches the parent and its running child at their safe points, also between
  automatic retries (decision 12), and with no parent yet the request's flag
  stops the run at its first safe point. `request cancel` of the promote or
  close request stops a resolution's publication of its context child
  (decision 34). It asks nothing of `operation resume`, even while a resume
  continues a parent (R-34). Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): it also reaches `ticket withdraw-closure` and `ticket close` in a pull-request repository, the parent and its running child at their safe points, as for a direct close.
- **Lost stdout** exits 1. The work's effects stay, `request show` returns
  the stored result, and a replay under the same request ID makes no second
  push, file or checkpoint.

The accepted local-write interruption window (decision 8) remains: create,
enable or remote select can stop between writing `.manyhands/config.toml` and
committing it, leaving a dirty-worktree refusal on retry. Remove the uncommitted
configuration for create/enable, or restore its committed content for remote
select, then retry the same request. C4 owns later operation abandonment.
Amended 2026-10-30 by C4 (R-1 and R-30): `operation abandon` is available,
as its taxonomy row says.

## Recovery tables

Amended 2026-11-03 by C5 (decision 4; R-10; the C5 design's Recovery
Tables). These tables say, for each family of verbs, what to run next after
a recoverable answer. Help and its schema do not change (decision 4).

The historical C2–C5 golden-parsed families below retain their original scope;
the Polling family describes default `poll once`. The new `context retire` and
explicit opted-in pass use the separate delivered
[numeric/finality/recovery table](#request-finality-numeric-exits-and-current-recovery)
above. It includes success, non-success, item-only resume and preserving escape
without changing the six-family parser or pretending new fault rows have binary
goldens. Its linked index-pending/stopped fixtures are existing Tasks 5–6 evidence.

Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): the recoverable answers of `context cleanup` use that table too, with the rows added after it: no row is added for it to the six-family parser's Lifecycle family. Its goldens pin its answers outside those tables: `cli_v1/context_cleanup_blocked.json` and `context_cleanup_blocked_text.txt`, `cli_v1/context_cleanup_preview.json`, `cli_v1/context_cleanup_ok_no_remote.json`, `mutation_v1/context_cleanup_preview.json` and `mutation_v1/context_cleanup_ok.json`.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-1 and R-38): the rule below, that "for C5's verbs every recoverable code of the C5 design's outcome tables has a row, or a reason below", is read of the verbs those tables hold. The ten verbs this Cycle catalogues as C5 are not in them, and no family of the six gains the four definition writes, whose rows sit apart as `context cleanup`'s do. Their recoverable answers are `setup_pending`, `pull_request_mode`, `invalid_configuration`, `wrong_branch`, `worktree_not_clean`, `external_change`, `identity_required`, `recovery_required`, `busy` and `discovery_pending` (the write's table in [Definition writes](#definition-writes) gives each its exit and whether the request is kept), and the audit's C5 bindings table holds their result sets, so that the exit tables account for the codes they bring into the C5 union (`wrong_branch`, `occupied_path`, `path_not_found` and `pull_request_mode`, each named by a `cli` case). Their goldens and tests pin their answers outside the six-family parser: `mutation_v1/agent_add.json`, `agent_save.json`, `queue_add.json`, `queue_save.json` and `agent_add_pull_request_mode.json`, `tests/cli/factory.rs` (`every_write_refusal_answers_its_code`) and `tests/mutation_replay/definitions.rs`. The six reads, `factory approve` among them, answer no recoverable code of their own beyond what any read answers.

Amended 2026-12-08 by Wave 07 Cycle 06 (vh-eqzn3): the factory's four verbs, `factory setup`, `factory run`, `factory stop` and `factory status`, are in no family of these tables and have no rows in them, as Cycle 04's are not; the paragraph of 2026-12-07 above says where their codes are pinned.

Amended 2026-12-10 by Wave 07 Cycle 06c (vh-0z35y): `factory clear` is in no family of these tables and has no rows in them, as the factory's other verbs are not; its codes are `ok`, `already_applied`, `invalid_id`, `invalid_path`, `item_not_found`, `internal_error` (a store or configuration that cannot be read or written) and `usage_error` (`--repo`, or no `--id`, refused before the verb is reached), pinned by `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`.

Amended 2026-12-10 by Wave 07 Cycle 07 (vh-pwd36): `factory check` is in no family of these tables either, and has no row in them; the paragraph of 2026-12-10 that adds `sandbox_unavailable` (under "JSON v1 and human output" above) says where its code is pinned.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-7 and K-11): `factory login` is in no family of these tables either, and has no row in them; its codes are `ok`, `cancelled`, `unlock_failed`, `busy`, `usage_error`, `sandbox_unavailable`, `invalid_configuration`, `invalid_path`, `platform_unsupported` and `internal_error`, pinned by `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`. The internal entry's new stage and option are in the paragraph of 2026-12-11 under "JSON v1 and human output" above.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-10 and K-11): `factory follow` is in no family of these tables either, and has no row in them; its codes are `ok`, `usage_error`, `invalid_configuration`, `invalid_path` and `internal_error`, pinned by `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`.

Amended 2026-12-28 by ticket vh-ra8h5: `factory resume` is in no family of these tables either, and has no row in them; its codes are `ok`, `already_applied`, `usage_error`, `invalid_path` and `internal_error`, pinned by `tests/cli/factory.rs`.

A **recoverable** code is one whose answer has a way on: its class is
blocked (exit 3), transient (5), incomplete (4) or cancelled (130), or the
answer is partial, exit 4, after a durable effect. Input failures (exit 2)
and unexpected failures (exit 1) are not rows; each verb's own tests pin
their answers and any `next:` line.

Each row names:

- **Verb**: one verb, or verbs that share one binding, whose golden stands
  for each of them (decision 27; for the lifecycle verbs, `ticket close`'s,
  while the promotion's run asserts the same answer).
- **Code**: the result code.
- **Next**: a recovery action the JSON envelope offers, such as
  `request.retry`; or a `manyhands-cli <resource> <verb>` line that human
  output prints, with its placeholders; or `none` when the answer offers
  nothing, and its message, note or data say the way on (a selection to
  make, a repair outside, a new request). When an answer offers several, the
  golden holds them all, in order; the row names the one it is about.
- **Exit**: the process exit.
- **Golden**: under `tests/fixtures/`: a JSON envelope (`cli_v1/` from the
  binary, or `mutation_v1/` from the mutation boundary, whose envelope the
  binary prints unchanged), or a human transcript (`cli_v1/*.txt`).

`tests/cli/recovery_tables.rs` parses these tables. Each golden must exist,
be an answer of the row's verb, and hold the row's code, next action and
exit. For C5's verbs every recoverable code of the C5 design's outcome
tables has a row, or a reason below. An earlier verb's row holds a code of
its Cycle's audit union, and every recoverable code of that union has a row
for one of the Cycle's verbs, or a reason below.

### Authoring

| Verb | Code | Next | Exit | Golden |
| --- | --- | --- | --- | --- |
| `document save`, `ticket save` | `identity_required` | `repo.identity_set` | 3 | `mutation_v1/ticket_save_identity_required.json` |
| `document save`, `ticket save` | `discovery_pending` | `operation.resume` | 4 | `mutation_v1/ticket_save_discovery_pending.json` |
| `folder create` | `discovery_pending` | `index.refresh` | 4 | `mutation_v1/folder_create_discovery_pending.json` |
| `document repair`, `ticket repair` | `discovery_pending` | `operation.resume` | 4 | `mutation_v1/document_repair_discovery_pending.json` |
| `document repair`, `ticket repair` | `external_change` | `request.prepare` | 3 | `mutation_v1/document_repair_external_change.json` |
| `document move` | `external_change` | `none` | 3 | `mutation_v1/document_move_external_change.json` |
| `document save`, `ticket save` | `external_change` | `repo.inspect` | 3 | `mutation_v1/ticket_save_reentered_external_change.json` |
| `document save`, `ticket save` | `busy` | `request.retry` | 5 | `mutation_v1/ticket_save_busy.json` |
| `document save`, `ticket save` | `cancelled` | `none` | 130 | `mutation_v1/ticket_save_cancelled.json` |
| `document save`, `ticket save` | `internal_error` | `request.retry` | 4 | `mutation_v1/ticket_save_partial.json` |
| `document save`, `ticket save` | `index_unavailable` | `index.rebuild` | 3 | `mutation_v1/ticket_save_index_unavailable.json` |
| `index refresh` | `index_unavailable` | `index.rebuild` | 3 | `mutation_v1/index_refresh_index_unavailable.json` |
| `index refresh` | `repository_not_registered` | `index.rebuild` | 3 | `mutation_v1/index_refresh_repository_not_registered.json` |
| `document save` | `repository_not_registered` | `none` | 3 | `cli_v1/document_save_repository_not_registered.json` |
| `index rebuild` | `repository_inaccessible` | `none` | 3 | `mutation_v1/index_rebuild_repository_inaccessible.json` |
| `ticket save` | `ticket_closed` | `none` | 3 | `cli_v1/ticket_save_ticket_closed.json` |
| `document save`, `ticket save` | `worktree_not_clean` | `none` | 3 | `mutation_v1/ticket_save_worktree_not_clean.json` |
| `ticket create` | `initials_required` | `repo.identity_set` | 3 | `mutation_v1/ticket_create_initials_required.json` |
| `ticket create` | `invalid_slug_configuration` | `repo.inspect` | 3 | `mutation_v1/ticket_create_invalid_slug_configuration.json` |
| `document repair`, `ticket repair` | `identity_ambiguous` | `none` | 3 | `cli_v1/document_repair_identity_ambiguous.json` |
| `folder create`, `document create`, `document save`, `document move`, `document repair`, `ticket create`, `ticket save`, `ticket slug-assign`, `ticket repair` | `setup_pending` | `repo.inspect` | 3 | `mutation_v1/ticket_create_setup_pending.json` |

### Repository and credentials

| Verb | Code | Next | Exit | Golden |
| --- | --- | --- | --- | --- |
| `repo enable` | `identity_required` | `repo.identity_set` | 3 | `cli_v1/repo_enable_identity_required.json` |
| `repo create` | `identity_required` | `none` | 3 | `cli_v1/repo_create_identity_required.json` |
| `remote select` | `identity_required` | `repo.identity_set` | 3 | `cli_v1/remote_select_identity_required_text.txt` |
| `repo create`, `repo enable` | `confirmation_required` | `request.prepare` | 3 | `mutation_v1/repo_enable_confirmation_required.json` |
| `repo create`, `repo enable` | `confirmation_not_found` | `request.prepare` | 3 | `mutation_v1/repo_enable_confirmation_not_found.json` |
| `repo create`, `repo enable` | `confirmation_expired` | `request.prepare` | 3 | `mutation_v1/repo_enable_confirmation_expired.json` |
| `repo create`, `repo enable` | `confirmation_used` | `none` | 3 | `mutation_v1/repo_enable_confirmation_used.json` |
| `repo create`, `repo enable` | `external_change` | `request.prepare` | 3 | `mutation_v1/repo_enable_external_change.json` |
| `repo identity-set` | `external_change` | `request.prepare` | 3 | `mutation_v1/repo_identity_set_external_change.json` |
| `host approve`, `host replace` | `external_change` | `request.prepare` | 3 | `mutation_v1/host_approve_external_change.json` |
| `repo create`, `repo enable` | `invalid_configuration` | `repo.inspect` | 3 | `mutation_v1/repo_enable_invalid_configuration.json` |
| `repo create`, `repo enable` | `registration_pending` | `request.retry` | 4 | `mutation_v1/repo_enable_registration_pending.json` |
| `repo create`, `repo enable` | `internal_error` | `request.retry` | 4 | `mutation_v1/repo_create_partial.json` |
| `repo create`, `repo enable` | `worktree_conflicted` | `none` | 3 | `mutation_v1/repo_enable_worktree_conflicted.json` |
| `repo create`, `repo enable` | `wrong_branch` | `none` | 3 | `mutation_v1/repo_enable_wrong_branch.json` |
| `remote add` | `discovery_pending` | `operation.resume` | 4 | `mutation_v1/remote_add_discovery_pending.json` |
| `remote select` | `discovery_pending` | `operation.resume` | 4 | `mutation_v1/remote_select_discovery_pending.json` |
| `remote remove` | `publication_remote_in_use` | `none` | 3 | `mutation_v1/remote_remove_publication_remote_in_use.json` |
| `host approve` | `host_mismatch` | `none` | 3 | `cli_v1/host_approve_host_mismatch.json` |
| `host approve` | `host_replacement_required` | `host.replace` | 3 | `cli_v1/host_approve_host_replacement_required.json` |
| `host observe` | `repository_not_registered` | `index.rebuild` | 3 | `mutation_v1/host_observe_repository_not_registered.json` |
| `key generate` | `unlock_required` | `none` | 3 | `cli_v1/key_generate_unlock_required.json` |
| `key generate` | `recovery_required` | `request.retry` | 4 | `mutation_v1/key_generate_interrupted.json` |
| `key delete` | `recovery_required` | `request.retry` | 4 | `mutation_v1/key_delete_interrupted.json` |
| `key remove` | `selected_key_in_use` | `none` | 3 | `mutation_v1/key_remove_selected.json` |
| `repo enable`, `remote select`, `remote remove` | `setup_pending` | `repo.inspect` | 3 | `mutation_v1/remote_select_setup_pending.json` |
| `repo enable`, `remote select` | `remote_primary_missing` | `none` | 3 | `mutation_v1/repo_enable_remote_primary_missing.json` |
| `repo enable` | `no_selected_key` | `request.retry` | 4 | `mutation_v1/repo_enable_setup_recorded.json` |
| `remote select` | `no_selected_key` | `request.retry` | 4 | `mutation_v1/remote_select_setup_recorded.json` |
| `remote select`, `host approve`, `host replace`, `host observe` | `publication_off` | `none` | 3 | `mutation_v1/remote_select_publication_off.json` |

### Collaboration

| Verb | Code | Next | Exit | Golden |
| --- | --- | --- | --- | --- |
| `comment add` | `push_rejected` | `request.retry` | 4 | `mutation_v1/comment_add_push_rejected.json` |
| `comment add` | `ticket_closed` | `none` | 3 | `cli_v1/comment_add_ticket_closed.json` |
| `item republish` | `ticket_closed` | `none` | 3 | `mutation_v1/item_republish_ticket_closed.json` |
| `item republish` | `external_change` | `request.prepare` | 3 | `mutation_v1/item_republish_external_change.json` |
| `item republish` | `publication_remote_required` | `none` | 3 | `cli_v1/item_republish_publication_remote_required.json` |
| `item sync` | `publication_remote_required` | `none` | 3 | `mutation_v1/item_sync_publication_remote_required.json` |
| `repo sync` | `publication_remote_required` | `none` | 3 | `cli_v1/repo_sync_publication_remote_required.json` |
| `item sync` | `remote_branch_deleted` | `request.cancel` | 3 | `mutation_v1/item_sync_remote_branch_deleted.json` |
| `repo sync` | `primary_has_local_commits` | `none` | 3 | `mutation_v1/repo_sync_primary_has_local_commits.json` |
| `item sync`, `repo sync` | `host_approval_required` | `host.approve` | 3 | `mutation_v1/repo_sync_host_approval_required.json` |
| `item sync`, `repo sync` | `host_replacement_required` | `host.replace` | 3 | `mutation_v1/repo_sync_host_replacement_required.json` |
| `item sync`, `repo sync` | `no_selected_key` | `request.retry` | 3 | `mutation_v1/repo_sync_no_selected_key.json` |
| `item sync`, `repo sync` | `key_unavailable` | `request.retry` | 3 | `mutation_v1/repo_sync_key_unavailable.json` |
| `item sync`, `repo sync` | `key_rejected` | `request.retry` | 3 | `mutation_v1/repo_sync_key_rejected.json` |
| `item sync`, `repo sync` | `unlock_required` | `request.retry` | 3 | `mutation_v1/repo_sync_unlock_required.json` |
| `item sync`, `repo sync` | `unlock_failed` | `request.retry` | 3 | `mutation_v1/repo_sync_unlock_failed.json` |
| `item sync`, `repo sync` | `push_rejected` | `request.retry` | 3 | `mutation_v1/repo_sync_push_rejected.json` |
| `item sync`, `repo sync` | `recovery_required` | `repo.inspect` | 3 | `mutation_v1/repo_sync_recovery_required.json` |
| `item sync`, `repo sync` | `poll_yielding` | `request.retry` | 5 | `mutation_v1/repo_sync_poll_yielding.json` |
| `item sync`, `repo sync` | `transport_unavailable` | `request.retry` | 5 | `mutation_v1/repo_sync_transport_unavailable.json` |
| `conflict resolve` | `external_change` | `none` | 3 | `mutation_v1/conflict_resolve_external_change.json` |
| `conflict resolve` | `original_request_required` | `request.retry` | 3 | `mutation_v1/conflict_resolve_original_request_required.json` |
| `operation resume` | `original_request_required` | `request.retry` | 3 | `mutation_v1/operation_resume_original_request_required.json` |
| `operation abandon` | `recovery_required` | `repo.inspect` | 3 | `cli_v1/context_operation_abandon_refused.json` |
| `comment add`, `item sync`, `repo sync`, `item republish`, `conflict resolve` | `setup_pending` | `repo.inspect` | 3 | `mutation_v1/repo_sync_setup_pending.json` |
| `item sync`, `repo sync`, `item republish`, `conflict resolve`, `operation resume` | `publication_off` | `none` | 3 | `mutation_v1/item_sync_publication_off.json` |

### Lifecycle

| Verb | Code | Next | Exit | Golden |
| --- | --- | --- | --- | --- |
| `ticket close` | `recovery_required` | `repo.inspect` | 3 | `cli_v1/ticket_close_blocked.json` |
| `document promote` | `recovery_required` | `repo.inspect` | 3 | `cli_v1/document_promote_blocked.json` |
| `document promote`, `ticket close`, `ticket withdraw-closure` | `recovery_required` | `request.retry` | 3 | `cli_v1/ticket_close_prepare_held.json` |
| `ticket close` | `recovery_required` | `manyhands-cli ticket close` | 3 | `cli_v1/ticket_close_prepare_held_text.txt` |
| `ticket close` | `recovery_required` | `manyhands-cli context observe-local` | 3 | `cli_v1/ticket_close_prepare_conflict_text.txt` |
| `document promote` | `recovery_required` | `manyhands-cli context observe-local` | 3 | `cli_v1/document_promote_prepare_conflict_text.txt` |
| `ticket close` | `recovery_required` | `manyhands-cli ticket save` | 3 | `cli_v1/ticket_close_prepare_context_missing_text.txt` |
| `document promote` | `recovery_required` | `manyhands-cli document save` | 3 | `cli_v1/document_promote_prepare_context_missing_text.txt` |
| `ticket close` | `recovery_required` | `manyhands-cli poll once` | 3 | `cli_v1/ticket_close_prepare_primary_ahead_text.txt` |
| `ticket close` | `recovery_required` | `manyhands-cli poll once` | 3 | `cli_v1/ticket_close_prepare_primary_missing_text.txt` |
| `ticket close` | `recovery_required` | `manyhands-cli poll once` | 3 | `cli_v1/ticket_close_prepare_remote_unknown_text.txt` |
| `ticket close` | `recovery_required` | `request.retry` | 4 | `mutation_v1/ticket_close_checkpoint_merge_refused.json` |
| `ticket close` | `recovery_required` | `manyhands-cli context observe-local` | 4 | `cli_v1/ticket_close_checkpoint_merge_refused_text.txt` |
| `document promote` | `identity_required` | `repo.identity_set` | 3 | `cli_v1/document_promote_identity_required.json` |
| `ticket close` | `identity_required` | `repo.identity_set` | 3 | `cli_v1/ticket_close_identity_required.json` |
| `ticket close` | `ticket_closed` | `none` | 3 | `mutation_v1/ticket_close_ticket_closed.json` |
| `ticket withdraw-closure` | `ticket_closed` | `none` | 3 | `cli_v1/ticket_withdraw_closure_ticket_closed.json` |
| `ticket withdraw-closure` | `publication_remote_required` | `none` | 3 | `cli_v1/ticket_withdraw_closure_publication_remote_required.json` |
| `ticket close`, `document promote`, `ticket withdraw-closure` | `publication_off` | `none` | 3 | `mutation_v1/ticket_close_publication_off.json` |
| `document promote` | `push_rejected` | `request.retry` | 4 | `mutation_v1/document_promote_push_rejected.json` |
| `ticket close` | `push_rejected` | `request.retry` | 4 | `mutation_v1/ticket_close_push_rejected.json` |
| `document promote` | `push_rejected` | `request.retry` | 4 | `mutation_v1/document_promote_deletion_rejected.json` |
| `ticket close` | `push_rejected` | `request.retry` | 4 | `mutation_v1/ticket_close_deletion_rejected.json` |
| `document promote` | `discovery_pending` | `request.retry` | 4 | `mutation_v1/document_promote_discovery_pending.json` |
| `ticket close` | `discovery_pending` | `request.retry` | 4 | `mutation_v1/ticket_close_discovery_pending.json` |
| `document promote`, `ticket close`, `ticket withdraw-closure` | `cancelled` | `request.retry` | 130 | `mutation_v1/ticket_close_cancelled.json` |
| `document promote`, `ticket close` | `external_change` | `request.prepare` | 3 | `mutation_v1/ticket_close_external_change.json` |
| `document promote`, `ticket close` | `external_change` | `request.retry` | 3 | `mutation_v1/ticket_close_primary_advanced.json` |
| `document promote`, `ticket close` | `confirmation_not_found` | `request.prepare` | 3 | `mutation_v1/ticket_close_confirmation_not_found.json` |
| `document promote`, `ticket close` | `confirmation_expired` | `request.prepare` | 3 | `mutation_v1/ticket_close_confirmation_expired.json` |
| `document promote`, `ticket close` | `busy` | `request.retry` | 5 | `mutation_v1/ticket_close_busy.json` |
| `document promote`, `ticket close` | `poll_yielding` | `request.retry` | 4 | `mutation_v1/ticket_close_poll_yielding.json` |
| `document promote`, `ticket close` | `remote_branch_deleted` | `request.cancel` | 3 | `mutation_v1/ticket_close_remote_branch_deleted.json` |
| `document promote`, `ticket close` | `host_approval_required` | `request.retry` | 4 | `mutation_v1/ticket_close_host_approval_required.json` |
| `document promote`, `ticket close` | `host_replacement_required` | `request.retry` | 3 | `mutation_v1/ticket_close_host_replacement_required.json` |
| `document promote`, `ticket close` | `unlock_required` | `request.retry` | 3 | `mutation_v1/ticket_close_unlock_required.json` |
| `document promote`, `ticket close` | `transport_unavailable` | `request.retry` | 5 | `mutation_v1/ticket_close_transport_unavailable.json` |
| `document promote`, `ticket close`, `ticket withdraw-closure` | `setup_pending` | `repo.inspect` | 3 | `mutation_v1/ticket_close_setup_pending.json` |

The refused closure checkpoint merge prints the four `context` lines, in
order, before `request.retry` and `repo.inspect`; the walk through them,
then the same `ticket close`, is `the_refused_merges_route_finishes_the_close`
and `c5_lifecycle_refused_checkpoint_merge_repaired_close`. A child's
retained conflict also prints `conflict show` and `conflict resolve` of the
parent's operation (decision 34; `c5_lifecycle_walk_retained_conflict_close`),
under the same `recovery_required` and `request.retry` as the row above.

Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): `ticket withdraw-closure` joins this family. Where a row names it with `ticket close`, the golden is `ticket close`'s, which stands for the withdraw as it does for the promotion (decision 27); the withdraw's own goldens are the two rows above that name it alone. Every other recoverable answer of a pull-request close or withdraw is the lifecycle binding's own, or a stop of its synchronization, which answers as `item sync` answers that stop with the same request as the way out, and has no row of its own here. The way out of a branch record whose publication remote changed or is gone is `manyhands-cli item sync --repo R --id I`, which no golden here holds.

Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): the pull-request `document promote` joins the sentence above that every other recoverable answer of a pull-request close or withdraw has no row of its own here, and no row or golden is added for it. Where a row above names `document promote` with `ticket close`, the golden is `ticket close`'s, as for a direct promote. The pull-request promote's other recoverable answers are the lifecycle binding's own, or a stop of its synchronization, which answers as `item sync` answers that stop with the same request as the way out: a blocked prepare (the `lifecycle_blocked` shape), `remote_branch_deleted` after the record finished (the way out is `manyhands-cli item republish --repo R --id I --prepare` and then `manyhands-cli document promote --repo R --id I --prepare`, told by the answer's data, so no golden here holds it), and `recovery_required` with the blocker `history_unresolved` (the way out is `item resolve-history`). The row `document promote, ticket close | remote_branch_deleted | request.cancel` stays the one of a promote or close whose child met the deleted branch before the record finished.

### Local sync

| Verb | Code | Next | Exit | Golden |
| --- | --- | --- | --- | --- |
| `context sync-local` | `discovery_pending` | `request.retry` | 4 | `cli_v1/context_sync_local_discovery_pending.json` |
| `context sync-local` | `external_change` | `repo.inspect` | 3 | `cli_v1/context_sync_local_stale.json` |
| `context sync-local` | `external_change` | `manyhands-cli context observe-local` | 3 | `cli_v1/context_sync_local_stale_text.txt` |
| `context sync-local` | `worktree_not_clean` | `manyhands-cli context observe-local` | 3 | `cli_v1/context_sync_local_dirty_text.txt` |
| `context sync-local` | `identity_required` | `repo.identity_set` | 3 | `cli_v1/context_sync_local_identity_required.json` |
| `context sync-local` | `recovery_required` | `manyhands-cli context show-local` | 4 | `cli_v1/context_sync_local_conflict_text.txt` |
| `context sync-local` | `recovery_required` | `repo.inspect` | 4 | `cli_v1/context_sync_local_external_only.json` |
| `context sync-local` | `recovery_required` | `none` | 3 | `cli_v1/context_sync_local_unrelated.json` |
| `context sync-local` | `recovery_required` | `none` | 3 | `cli_v1/context_sync_local_closures.json` |
| `context sync-local` | `recovery_required` | `repo.inspect` | 3 | `cli_v1/context_sync_local_unsupported.json` |
| `context sync-local` | `recovery_required` | `repo.inspect` | 3 | `cli_v1/context_sync_local_closure_past_closing.json` |
| `context sync-local` | `busy` | `none` | 5 | `cli_v1/context_sync_local_busy.json` |
| `context sync-local` | `cancelled` | `none` | 130 | `cli_v1/context_sync_local_cancelled.json` |
| `context resolve-local` | `external_change` | `manyhands-cli context show-local` | 3 | `cli_v1/context_resolve_local_stale_text.txt` |
| `context resolve-local` | `external_change` | `request.retry` | 3 | `cli_v1/context_resolve_local_after_partial_text.txt` |
| `context resolve-local` | `recovery_required` | `none` | 3 | `cli_v1/context_resolve_local_external_only.json` |
| `context resolve-local` | `cancelled` | `none` | 130 | `cli_v1/context_resolve_local_cancelled.json` |
| `context sync-local`, `context resolve-local` | `setup_pending` | `repo.inspect` | 3 | `mutation_v1/local_sync_setup_pending.json` |

A synchronization cancelled at a safe point is final, and a new request,
with a fresh observation, merges; a resolution cancelled keeps its request
accepted, and the same request with the same sources finishes it (the
gate's contract). An unrelated history, incompatible closures and an
external-only conflict are repaired outside, with Git, and then the
synchronization's request is sent again. `busy` from a cache lock held
before acceptance names no request (C5 design, Known Limits).

### Polling

| Verb | Code | Next | Exit | Golden |
| --- | --- | --- | --- | --- |
| `poll once` | `publication_remote_required` | `none` | 3 | `cli_v1/poll_once_no_remote.json` |
| `poll once` | `publication_off` | `none` | 3 | `mutation_v1/poll_once_publication_off.json` |
| `poll once` | `busy` | `request.retry` | 5 | `cli_v1/poll_once_busy.json` |
| `poll once` | `busy` | `manyhands-cli operation resume` | 5 | `cli_v1/poll_once_busy_text.txt` |
| `poll once` | `host_approval_required` | `host.approve` | 3 | `cli_v1/poll_once_host_stop.json` |
| `poll once` | `unlock_required` | `none` | 3 | `cli_v1/poll_once_unlock_stop.json` |
| `poll once` | `no_selected_key` | `none` | 3 | `mutation_v1/poll_once_key_rejected_reentered.json` |
| `poll once` | `key_rejected` | `none` | 3 | `mutation_v1/poll_once_key_rejected.json` |
| `poll once` | `transport_unavailable` | `none` | 5 | `mutation_v1/poll_once_transport_unavailable.json` |
| `poll once` | `repository_inaccessible` | `none` | 3 | `mutation_v1/poll_once_repository_inaccessible.json` |
| `poll once` | `cancelled` | `none` | 130 | `mutation_v1/poll_once_cancelled.json` |
| `poll once` | `recovery_required` | `request.retry` | 3 | `mutation_v1/poll_once_interrupted.json` |
| `poll once` | `poll_yielding` | `request.retry` | 5 | `mutation_v1/poll_once_poll_yielding.json` |
| `poll once` | `discovery_pending` | `index.refresh` | 4 | `mutation_v1/poll_once_discovery_pending.json` |
| `poll configure`, `poll pause`, `poll resume` | `repository_not_registered` | `index.rebuild` | 3 | `mutation_v1/poll_pause_not_registered.json` |
| `poll configure`, `poll pause`, `poll resume` | `index_unavailable` | `index.rebuild` | 3 | `mutation_v1/poll_pause_index_unavailable.json` |

A poll's stop is final (R-18): `none` here means a **new request** polls
again once the cause is corrected, by `key select`, a terminal for the
passphrase, `host approve`, or a selected publication remote. `busy` keeps
the request accepted, and the same request polls once the holder lets go.

**History repair goldens.** Amended 2026-11-07 by vh-hyksw (the remote
history repair). They hold no row above, because the recovery-tables test
fixes the verbs of each family, but each is pinned by the CLI and mutation
contract tests. Eight are under `mutation_v1/`:
`item_resolve_history.json`, `item_resolve_history_preview.json`,
`item_resolve_history_already_applied.json`,
`item_resolve_history_invalid_input.json` (`--as release`: `invalid_input`,
exit 2), `remote_resolve_history.json`,
`remote_resolve_history_preview.json`,
`remote_resolve_history_already_applied.json` and
`remote_resolve_history_recovery_required.json` (a context still reads
unknown: `recovery_required`, exit 3, `repo.inspect`). One is under
`read_v1/`: `remote_history.json` (`ok`, exit 0, with an unresolved, a
present and a resolved entry). A synchronization that meets unresolved
history answers `recovery_required` with the recovery action `remote.history`
(argument `root`) and no `request.retry`; human output prints it as
`manyhands-cli remote history --repo <root>`. A lifecycle prepare answers
`recovery_required` with `repo.inspect` and the blocker `history_unresolved`,
whose way out is `resolve_history`. The registry of recovery actions gains
`remote.history`.

Amended 2026-12-28 by `01M4H33R34Z7C7EEKTY1ZCT950` (`conflict abandon`): the
registry of recovery actions gains `conflict.show` and `conflict.abandon`, each
taking `root` and setting `operation_id` to the synchronization whose pending
conflict holds the repository. They are offered with the `busy` such a conflict
causes (whose `data.blocker` names the synchronization, with `live` false, as a
stale holder is named) and with the `recovery_required` of an updating `poll
once` it refuses; human output prints them as `manyhands-cli conflict show
--repo <root> --operation-id <id>` and `conflict abandon ... --prepare`. The
failure codes of an operation (`operation list`, `operation show`) gain
`conflict_pending`, which a row that stands at a pending conflict carries
whatever its own outcome says; its human line adds `conflict: conflict show,
then conflict resolve or conflict abandon`, and its `next_action` stays `resume`.
The preview effects gain `worktree_restored`, `conflict_closed` and
`parent_waiting`. The goldens are `mutation_v1/conflict_abandon_preview.json`
and `mutation_v1/conflict_abandon.json`.

### Codes with no golden

| Scope | Code | Reason |
| --- | --- | --- |
| C2 | `busy` | C2's exit table (`tests/cli/exits.rs`) reaches it through the binary (`remote add` with the lease held, row `busy`, exit 5) and pins code and exit; it records no golden. `request.retry` follows, as for every `busy`. A pull-request `repo enable`, a `remote select` on the setup path and `repo setup-cancel` also answer it, from the setup lock or the repository lease, and the same request goes on (`src/repository/setup/publish_tests.rs`, `s9_a_second_setup_operation_is_busy`). |
| C2 | `cancelled` | C2's exit table (`tests/cli/exits.rs`) reaches it at a consent prompt (`ctrl_c_at_consent_is_cancelled_and_restores_the_terminal`, exit 130); a prompt's cancellation is CLI-built, with no stored answer to hold, and only the unused confirmation remains. |
| C2 | `host_approval_required` | A setup's host stop, in a pull-request `repo enable`, a `remote select` on the setup path or a `repo setup-cancel` that must connect, needs an SSH server whose key is not pinned, which C2's exit table (`tests/cli/exits.rs`) has none of; the library's SSH case reaches it (`tests/mutation_remote.rs`, `a_setup_branch_is_published_activated_changed_and_cancelled`, which then approves the host); no golden. `host.approve` follows, and `host.replace` for a changed key. `host observe` reports a missing pin as data. |
| C2 | `index_unavailable` | C2's exit table (`tests/cli/exits.rs`) reaches it (`remote add` over a corrupt registry, row `index`, exit 3); no golden. The authoring row's `index.rebuild` is the same answer. |
| C2 | `key_rejected` | C2's exit table (`tests/cli/exits.rs`) reaches it over SSH (`a_server_accepting_without_the_selected_key_is_key_rejected`, exit 3); no golden. The collaboration row's golden holds the same transport mapping. |
| C2 | `key_unavailable` | C2's exit table (`tests/cli/exits.rs`) reaches it (`observe_with_a_missing_selected_source_is_key_unavailable`, and `key delete` under an unsafe key-store lock); no golden. |
| C2 | `primary_has_local_commits` | A pull-request `repo enable` or a `remote select` on the setup path refuses a local primary with commits the remote's primary lacks, after it fetches the remote's primary, which needs an SSH server; the library's decision test pins it (`src/repository/setup/publish_tests.rs`, `s1_to_s4_publish_decides_on_the_fetched_base`), and the C4 row's `repo sync` golden holds the same data; no golden of C2's verbs. No recovery action follows, and the setup is ended. |
| C2 | `publication_remote_required` | C2's exit table (`tests/cli/exits.rs`) reaches it over SSH (`observe_without_a_publication_remote_is_publication_remote_required`); no golden; `remote select` follows. |
| C2 | `push_rejected` | C2's exit table (`tests/cli/exits.rs`) gives the reason: a defensive host error mapping, since C2's host verification never pushes. No fixture reaches it. The one C2 verb that deletes a ref, `repo setup-cancel`, answers it for a delete the server refused or lost, with `request.retry` (`src/repository/setup/cancel_tests.rs`). |
| C2 | `remote_already_set_up` | A pull-request `repo enable` whose remote's primary already holds a Manyhands configuration is refused after the fetch, which needs a server; the library's decision test pins it (`src/repository/setup/publish_tests.rs`, `s2_to_s4_a_refused_setup_is_ended`), and `tests/mutation_contract.rs` records the code with that reason; no golden. No recovery action follows, and the setup is ended: update the checkout and enable again, which registers it as a clone. |
| C2 | `remote_unavailable` | C2's exit table (`tests/cli/exits.rs`) gives the reason: libgit2's NotFound has no deterministic fixture, as F2 records. |
| C2 | `repository_inaccessible` | C2's exit table (`tests/cli/exits.rs`) reaches it (`repo remove --prepare` of an inaccessible root, row `inaccessible`, exit 3); no golden. |
| C2 | `transport_unavailable` | C2's exit table (`tests/cli/exits.rs`) reaches it over SSH (`a_wrong_passphrase_is_today_transport_unavailable_with_the_hint`, exit 5, defect `01M5E6DYJ6GN7DMW4424TH3V78`); no golden. |
| C2 | `unlock_failed` | C2's exit table (`tests/cli/exits.rs`) reaches it over SSH (`a_rejected_key_after_the_right_passphrase_is_unlock_failed`, exit 3); no golden. |
| C2 | `worktree_not_clean` | C2's exit table (`tests/cli/exits.rs`) reaches it (`remote select` over a dirty worktree, row `dirty`, exit 3); no golden. The authoring row's golden holds the same refusal. |
| C3 | `confirmation_required` | C3's exit table (`tests/cli/authoring_exits.rs`) reaches it through the binary (`without_a_terminal_a_repair_needs_a_confirmation`, exit 3); no golden. `request.prepare` follows, as the repository row's golden shows. |
| C3 | `confirmation_not_found` | C3's exit table (`tests/cli/authoring_exits.rs`) reaches it (`a_confirmation_presented_after_cache_loss_is_confirmation_not_found`); no golden. |
| C3 | `confirmation_used` | C3's exit table (`tests/cli/authoring_exits.rs`) reaches it (`repair_confirmations_refuse_changed_input_and_another_request`); no golden. |
| C3 | `confirmation_expired` | C3's exit table (`tests/cli/authoring_exits.rs`) gives the reason: repair consent expires after ten minutes on the library's clock, which an isolated CLI child cannot advance. |
| C3 | `invalid_configuration` | C3's exit table (`tests/cli/authoring_exits.rs`) reaches it (`document_create_authoring_refusals_reach_the_binary`); no golden. `repo.inspect` follows, as the repository row's golden shows. |
| C3 | `wrong_branch` | C3's exit table (`tests/cli/authoring_exits.rs`) reaches it (`document_create_authoring_refusals_reach_the_binary`); no golden. |
| C3 | `recovery_required` | C3's exit table (`tests/cli/authoring_exits.rs`) reaches it (`interrupted_saves_follow_the_required_outcomes`, exit 3); no golden. |
| C3 | `registration_pending` | C3's exit table (`tests/cli/authoring_exits.rs`) gives the reason: folder creation's pre-directory stale mark needs an injected registration failure, unavailable in the CLI child. |
| C4 | `busy` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it over SSH (`c4_conflicts_republish_busy_then_confirmed`, exit 5); no golden. `request.retry` follows. |
| C4 | `cancelled` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it over SSH (`c4_interruption_request_cancel_of_item_sync`, exit 130); no golden. A remote cancellation is final, and a new request completes the work. |
| C4 | `confirmation_required` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`an_abandon_of_a_remote_operation_is_refused_and_changes_nothing`); no golden. |
| C4 | `confirmation_not_found` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`an_unknown_confirmation_is_confirmation_not_found`); no golden. |
| C4 | `confirmation_used` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it over SSH (`c4_interruption_request_cancel_of_item_republish`); no golden. |
| C4 | `confirmation_expired` | C4's exit table (`tests/cli/collaboration_exits.rs`) gives the reason: a republish or abandon confirmation expires after ten minutes on the library's clock, which an isolated CLI child cannot advance. |
| C4 | `discovery_pending` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it over SSH, partial (`c4_interruption_index_hand_off_refused`, exit 4); no golden. |
| C4 | `identity_required` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`comment_add_without_an_identity_is_identity_required`, exit 3); no golden. `repo.identity_set` follows. |
| C4 | `index_unavailable` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`repo_sync_on_a_corrupt_registry_is_index_unavailable`); no golden. |
| C4 | `invalid_configuration` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`comment_add_refuses_what_authoring_refuses`); no golden. |
| C4 | `remote_unavailable` | C4's exit table (`tests/cli/collaboration_exits.rs`) gives the reason: libgit2's NotFound has no deterministic fixture. |
| C4 | `repository_inaccessible` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`c4_verbs_refuse_each_root`); no golden. |
| C4 | `repository_not_registered` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`c4_verbs_refuse_each_root`); no golden. `index.rebuild` follows, as the authoring row's golden shows. |
| C4 | `worktree_conflicted` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`repo_sync_of_a_conflicted_worktree_is_worktree_conflicted`); no golden. |
| C4 | `worktree_not_clean` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`comment_add_refuses_what_authoring_refuses`); no golden. |
| C4 | `wrong_branch` | C4's exit table (`tests/cli/collaboration_exits.rs`) reaches it (`comment_add_refuses_what_authoring_refuses`); no golden. |
| `poll once` | `remote_unavailable` | The stored `protocol_rejected` category's answer, pinned without a golden by `c5_poll_once_stored_protocol_rejected`: libgit2's NotFound, its only live source, has no deterministic fixture, and `tests/mutation_contract.rs` records the code under `CODES_NO_MUTATION_GOLDEN_HAS` and `CODES_NO_FIXTURE_CAN_PRODUCE`, which a golden would contradict without a named edit. A new request polls again. |

Amended 2026-11-25 by Wave 06 Cycle 02 (vh-c97se): `repo enable`, `remote select` and `repo setup-cancel` answer the transport stops of the rows above (`key_unavailable`, `key_rejected`, `unlock_required`, `unlock_failed`, `host_replacement_required`, `transport_unavailable`, `remote_unavailable`), `busy` and `recovery_required` with the recovery actions the rows above show for them where a golden exists: a setup request that is stopped keeps its request accepted, so `request.retry` sends the same request, a host stop offers `host.approve` or `host.replace`, and a `recovery_required` offers `repo.inspect` (the merged setup's, above). The `recovery_required` of `repo setup-cancel` for a setup that the remote's primary already holds (nothing changes; run `poll once`, which finishes a merged setup; `data.type` `setup`, recovery `repo.inspect`) has no row and no table reason, because C2 already has rows for the code with other verbs, which the table cannot also hold as a reason: it needs a fetch of the remote's primary, which C2's exit table has no SSH server for, no golden holds it, and the library's outcome table pins it (`src/repository/setup/cancel_tests.rs`, `cancel_outcomes`, the cases "already merged ...: recovery_required"). The library's setup tests pin them (`src/repository/setup/publish_tests.rs`, `poll_tests.rs`, `cancel_tests.rs` and `change_tests.rs`), and the SSH case pins the host stop, the empty remote and the guarded delete over a real transport. `setup_pending` has a row in each family whose verbs the gate refuses, each with a golden. A setup's stop answers `partial`, exit 4, whatever the code's own class (`no_selected_key` above).

## Alternatives, risks and required evidence

Amended 2026-10-18 by C1: the structured-input rationale below applies to
mutations; read inputs are flags.

Structured file/stdin mutation input is selected over large flag sets or an implicit
editor because it preserves multiline input and explicit concurrency tokens.
One final JSON object is selected over streaming all commands because callers
can inspect a single authoritative outcome.
Noninteractive secret ingestion and credential IPC are excluded by the selected
session model; this limits protected-key automation and is deliberate.

Acceptance requires real-process tests of every command's human/JSON result,
input failure, no-op and applicable recovery/exit class, with golden v1 schemas.
Pipe multiline/unicode bodies, invalid input, stdin EOF and terminal absence;
prove no prompt consumes body input. Run retries after lost stdout, partial
comment publication, indexing failure and cleanup failure, including cache loss
and altered-request rejection. Verify exact consent bindings, secret redaction,
unknown/changed hosts, explicit identity, missing keys and non-deletion of
imported key material.

Run the explicit CLI counterparts of all six PRD journeys with real repositories
and SSH transport; assert Git objects and canonical content, not only output
strings. The background
journey uses explicit `poll once` to prove the CLI counterpart; automatic
scheduling is desktop-only. Verify safe cancellation and overlap with a desktop
operation through the existing domain protocol, no resident worker after exit,
and no display or desktop dependency. Amended 2026-10-20 by C2: C1 reads and
C2's eighteen administration verbs now run through the executable. C2's empty,
existing-history and Unix generated-key onboarding journeys are in
`tests/cli_remote/journeys.rs`; exit, stdin/PTY and privacy evidence is in
`tests/cli/` and `tests/cli_remote/`. Synchronization and the remaining
PRD journeys remain obligations of later Cycles. Native CI runs after merge;
Windows prompting/key-file checks remain manual, not implied by Linux evidence.

### C3 evidence and documented examples

Amended 2026-10-24 by C3: all thirteen authoring/discovery verbs have real-binary
human/JSON evidence in [authoring reads](../../tests/cli/authoring_reads.rs),
[index](../../tests/cli/index.rs), [folders](../../tests/cli/folders.rs),
[documents](../../tests/cli/documents.rs),
[ticket authoring](../../tests/cli/ticket_authoring.rs),
[repair](../../tests/cli/repair.rs) and
[authoring exits](../../tests/cli/authoring_exits.rs). Closed inputs and examples
are checked by [input schemas](../../tests/cli/input_schemas.rs); output goldens
use the published v1 output schemas. The exit table accounts for the audit's
40 library / 42 CLI-inclusive codes, with nine no-op-capable mutations and
two explicit-index exceptions. Exit 4 is reasoned evidence backed by a library
actor leaving a save partial and the CLI completing it; exit 5 is reached
through a child-held lease, and repair cancellation/130 through a Unix PTY.
The repair actor's partial `internal_error` classifies as exit 4, not an
observed actor process exit. Windows repair consent remains a native manual
check; native CI runs after merge with separate authorization.

The nine linked example files in the input-schema table are the documented
examples. This outcome table is copied from Task 7's authoritative table for
[`every_c3_example_input_runs`](../../tests/cli/authoring_exits.rs#L1327)
(the `EXAMPLES` table and its fixture preparation are in the same file):

| Command | Fixture preparation | Code | Exit |
| --- | --- | --- | --- |
| `folder create` | absent docs/new-folder | `ok` | 0 |
| `document create` | example ID and docs/new.md absent | `ok` | 0 |
| `document save` | DOCUMENT_A on primary | `ok` | 0 |
| `document move` | DOCUMENT_A; absent docs/moved.md on primary | `ok` | 0 |
| `document repair` | marker-only file at example path | `ok` | 0 |
| `ticket create` | example ID absent; relationship IDs unknown | `ok` | 0 |
| `ticket save` | TICKET_A on primary | `ok` | 0 |
| `ticket repair` | marker-only file at example ticket path | `ok` | 0 |
| `ticket slug-assign` | open TICKET_C on primary, no slug | `ok` | 0 |

Each case gets a fresh `contract_repository` fixture with no remote; repairs
prepare and then confirm. The test validates the example before and after
substituting only `observation` and `destination_observation` with current
fixture tokens. Every other field, including IDs, paths, bodies and corrected
source, remains unchanged, and the example files themselves are not rewritten.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): the example files of `document create`, `document save`, `ticket create` and `ticket save` carry `"metadata": {"wave": "06"}`, and `comment add`'s example (C4, below) carries `"metadata": {"reviewed": true}`. The test substitutes nothing in them, so each runs through the binary with its `metadata`, and the schema check in [input schemas](../../tests/cli/input_schemas.rs) allows the open `metadata` object and no other.
The [execution ledger](../plans/2026-10-24-wave-03-cli-03-authoring-and-discovery-execution.md#task-7-part-b-evidence-and-checkpoint)
records the passed six-gate Part B checkpoint and 593 tests; Task 8's amendment
does not rerun them. Final Cycle verification and authorized dogfooding remain
Task 9 obligations.

### C4 evidence and known limits

Amended 2026-10-30 by C4 (R-24, R-25 and R-27; the limits, Task 12a's
rulings): the eight collaboration verbs have real-binary human/JSON
evidence in [discussion](../../tests/cli/discussion.rs),
[collaboration](../../tests/cli/collaboration.rs),
[conflicts](../../tests/cli/conflicts.rs) and
[republish](../../tests/cli/republish.rs). Two-clone SSH journeys, with
every output scanned for secrets and server text, are in
[collaboration](../../tests/cli_remote/collaboration.rs),
[conflicts](../../tests/cli_remote/conflicts.rs) and
[interruption](../../tests/cli_remote/interruption.rs); the last holds the
Unix pseudo-terminal Ctrl-C cases, `request cancel` from a second
invocation, and lost stdout. The
[exit table](../../tests/cli/collaboration_exits.rs) accounts for the
audit's 48 library / 50 CLI-inclusive codes by set equality, and reaches
exits 0, 1, 2, 3, 4, 5 and 130 through the binary with a C4 verb.
`remote_unavailable` and `confirmation_expired` carry reasons; off Unix,
`unlock_failed` and `original_request_required` do too, since only a
terminal or a read-only directory stages them. The C4 design and
[execution ledger](../plans/2026-10-26-wave-03-cli-04-discussion-and-sync-execution.md)
record each verb's outcome table and its cases. Native CI runs after merge
with its own authorization, and the Windows Ctrl-C handler is a native
check owed then.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): the `comment add` example carries `"metadata": {"reviewed": true}` and still runs through the binary, as the C3 evidence says of its four. The publication proof accepts a comment with metadata: its checkpoint commit is still pinned by its message, its parent and its one added file, and a retry that finds the comment file or an already committed checkpoint with other extra keys is refused as it is for a different body (`occupied_path`, or `recovery_required` once committed). A comment with metadata reaches `published` over SSH like any other; the existing `comment_publication` target covers it.

Human output spells out the way out of a deleted remote branch:
- an `operation resume` answered `remote_branch_deleted` offers no
  `request.cancel`, because a resume stops at no safe point. Its human
  output names the request that holds the reservation by its step, the
  publication's `comment add` or `item sync`: cancel it, send it once more,
  then run `item republish`. It also prints the republish's `--prepare`
  `next:` line when the item is known;
- `item sync` and `comment add` answered `remote_branch_deleted` print
  three `next:` lines: `request cancel`, the same request again, then
  `item republish --prepare`. For `conflict resolve` the first two name the
  request that holds the synchronization.

Known limits on main, which C4 states and does not work around:
- selecting a key after a publication remote is configured marks the
  repository's remote history unknown, and a context that was never
  published can then not be first-published from that registry
  (`01M66HFV44YXNQ7ANJVA16TQ1H`). C4's two-clone fixture selects each
  clone's key before it enables the repository. Amended 2026-11-07 by
  vh-hyksw (`01M66HFV44YXNQ7ANJVA16TQ1H`): fixed. A key selection or
  clearing only fences the polling configuration and keeps the remote
  evidence; only a change of the remote's identity (its name, primary branch
  or endpoint) forgets it, and then only for the contexts that exist, so a
  context created later is first-published. A registry that is really lost
  is repaired by `remote history`, `item resolve-history` and
  `remote resolve-history`;
- `remote select` commits the configuration but leaves the Git index stale
  for it, so the next `repo sync` answers `worktree_not_clean`
  (`01M669FJR27FRHCNPWAMD6VH4V`). C4's two-clone fixture seeds the publication
  remote in the server's primary instead. Amended 2026-11-03 by C5
  (decision 10): fixed. A successful `remote select`, its retry and its replay
  leave the index matching the commit, and the next synchronization goes on;
  C4's fixture seed stays. The key-before-remote limit above stays open, and
  C5's later-publication order (`key select`, then `remote select`) does not
  reach it. Amended 2026-11-07 by vh-hyksw: the key-before-remote limit is
  fixed, as above.

Amended 2026-10-30 by C4 (the final review's rulings). Three of C4's own
limits, which the final review recorded:
- a comment's publication stopped for an untrusted host answers
  `host_approval_required` or `host_replacement_required`, exit 4, with
  `request.retry` only: the comment's data names no host, and a new
  `item sync` meanwhile answers `busy`. `host observe --repo <root>` names
  the host and the key it presents without the reservation (with
  `--authority` for a push host that differs); `host approve`,
  or `host replace` naming the pinned fingerprint, is not blocked by it;
  then the same `comment add` request publishes. Amended 2026-12-27 by
  vh-rbqz2: fixed. The answer of `comment add`, of the resume of a comment's
  publication and of a resolution's continuation offers `host.approve` or
  `host.replace` first, with the `authority` and `root` of the host the
  comment's synchronization stopped for, then `request.retry` as before; the
  human output prints it as a `next:` line. No result code or recovery action
  kind is added (C4 decision 8);
- two requests resolving one conflict at once can leave an attempt with no
  owner. A later re-entry of the first request after a stop is treated as
  a new request, and `conflict show` names no `request_id` for the
  attempt. No data is lost;
- a file system refusal after `conflict resolve` has written a path
  answers `internal_error`, exit 4, with no recovery action. The effects say
  the write happened, and `conflict show` names `retry_resolution`, the way
  on. Amended 2026-12-25 by vh-eq3b1: the human output of that result, and
  of no other, prints `next: manyhands-cli conflict show --repo <root>
  --operation-id <operation>`, the operation the request named. The JSON
  envelope is unchanged: `conflict.show` is not a recovery action kind, and
  none is added (C4 decision 8).

The [C4 design's Known Limits](../plans/2026-10-26-wave-03-cli-04-discussion-and-sync-design.md#known-limits)
list the rest.

### C5 evidence and known limits

Amended 2026-11-03 by C5 (the C5 design's Inventory And Evidence, Journeys
and Known Limits). The ten C5 verbs have real-binary human/JSON evidence in
[lifecycle](../../tests/cli/lifecycle.rs), [polling](../../tests/cli/polling.rs)
and [local sync](../../tests/cli/local_sync.rs), and two-clone SSH evidence
in [lifecycle](../../tests/cli_remote/lifecycle.rs),
[polling](../../tests/cli_remote/polling.rs),
[the six journeys](../../tests/cli_remote/journeys_c5.rs) and
[interruption](../../tests/cli_remote/interruption.rs), which holds the
Ctrl-C, `request cancel`, lost-stdout and no-resident-worker cases. The
[inventory](../../tests/cli/inventory.rs) accounts for every approved
command, and the [recovery tables](#recovery-tables) test holds each row to
its golden. The [exit table](../../tests/cli/collaboration_exits.rs)
accounts for the audit's 46 library / 49 CLI-inclusive C5 codes by set
equality, and reaches exits 0, 1, 2, 3, 4, 5 and 130 through the binary
with a C5 verb. The library's outcome tables are in `tests/mutation_remote/`
(`c5_lifecycle`, `c5_cancel`, `c5_resume`, `c5_made_ready`, `c5_poll`).

Known limits C5 states and does not work around (the
[C5 design's Known Limits](../plans/2026-10-31-wave-03-cli-05-completion-and-polling-design.md#known-limits)
list them all):
- a closure records the repository's configured identity; there is no
  caller-chosen `closed_by` (decision 6);
- a CLI-only user sees `recovery_suspended` with no verb to clear it
  (decision 5), and a protected key answers `unlock_required` without a
  terminal;
- a retained conflict under a raised generation (`key select` or `key clear`,
  or the domain's own poll plan failure) leaves the promote or close request
  answering `recovery_required` with no CLI way out (decision 34 frees the
  unfenced case);
- a context child that holds a resolution and then meets its remote branch
  deleted loops: `request cancel` and the same request answer `cancelled`,
  the child is kept with its reservation, `item republish` is `busy`, and the
  request answers `remote_branch_deleted` again;
- a retried or superseding close reports its own pass: a close stopped on
  `remote_context_changed` answers `index_pending`, and `ticket ready` is
  the live view (decision 20);
- an add/add of a ticket file that reached primary by another commit was
  external-only (decision 30); an add/add of one canonical item, with
  the base absent, is now a canonical conflict that `context show-local` and
  `context resolve-local` handle (vh-a22w3), and only an add/add that is not
  the same canonical item stays external (the repair is with Git, then the
  synchronization's request again);
- with the repository's lease held past 250 ms a context's push does not
  advance tracking (a primary's fails `recovery_required`, finished by the
  same request), and with split fetch and push endpoints tracking moves only
  once the Fetch endpoint serves the pushed commit; until then
  promote-then-close can be refused `primary_ahead_of_remote` until
  `poll once`. Amended 2026-12-30 by vh-ymjt9: a push's first tracking ref
  and a split-endpoint move come from an exact fetch of the pushed ref from
  Fetch, so a context's first `item sync` now makes its tracking ref
  (decision 29);
- a published context with no tracking ref, which no fetch has seen gone,
  prepares `history_unknown`, not `remote_context_deleted`, and human output
  names `poll once`, then a new prepare; a deletion a fetch has observed,
  once its tracking ref is gone (pruned), answers `remote_context_deleted`
  (decision 35). Amended 2026-11-07 by vh-hyksw: that is `history_unknown`
  for a context that was proved published. A context whose history the
  evidence itself says is unknown (a lost cache or a changed remote) prepares
  `history_unresolved` instead, with `repo.inspect` and human output that
  names `remote history`: a poll cannot settle it. `item sync` of such a
  context answers `recovery_required` with the recovery action `remote.history`
  and no `request.retry`; only a push whose proof is not yet fetched keeps
  `history_unknown`, and `poll once` settles that. Amended 2026-11-27 by Wave 06 Cycle 04 (vh-rphcs): in a pull-request repository `history_unknown` does not block `document promote`'s prepare, because the confirm's fetch settles the history and a deleted branch answers `remote_branch_deleted` at confirm; `ticket close` and the direct promote keep it as a blocker;
- a contained context whose remote branch has no tracking ref and no proven
  push of its own keeps nothing on the remote to delete. Amended 2026-12-27
  by vh-ew8pt (`01M6K06B7H8V7347SRM3XGV7CB`): one that a proven push put on
  the remote (before vh-ymjt9 an `item sync`'s first push made no tracking ref) is deleted
  by the close or promote, guarded by the tip of the newest proven push,
  and its preview says `remote_branch: true`; a branch that has moved from
  that tip is kept and the cleanup waits (decision 32's withdrawn gap);
- policy verbs are last commit wins (decision 15); a killed poll whose
  request ID is lost is found through `operation list`;
- a result's `Item id:` carries no slug, while a preview shows `Slug:` and
  `made ready:` lines show theirs.
- a `conflict resolve` request resent by the lifecycle parent's ID after the
  parent minted a new child attempt answers `request_mismatch`; resend it by
  the child's ID, which its answer's data names (decision 34);
- a synchronization whose fetch meets the repository's lease held answers
  `internal_error`, not `busy`;
- `document promote` and `ticket close` print `progress: connecting` in a
  local-only run.

Follow-up candidates. This is the one list of them; none is opened without
the owner's go-ahead, and each is recorded in the C5 execution ledger:
1. **Performance profile** (decision 31): local sync's image-proof audit,
   which grows with stored syncs, and discovery's per-item history walk.
   Amended 2026-11-22 by vh-f3wts (`01M7RDVNZDCCVSMWHDY9503852`): settled.
   A command migrates the registry once, when it opens it, and that open
   audits only the schema and the unfinished records of the local
   synchronization journal; a guard audits the unfinished rows it scans,
   and a completed record is audited when a read uses it. So a command no
   longer audits every stored proof at each of its many registry opens.
   That journal's own transactions, such as those of
   `context observe-local` and `context sync-local`, still audit every
   record. An item context's activity is found by a first-parent walk
   restricted to the item's own paths that stops at the first commit
   touching them, and the primary's from a map that is advanced by the
   commits since its base
   ([index RFC](repository-index-persistence-and-refresh.md#per-context-indexing-amended-2026-11-21)).
2. **Reads by the latest copy** (decision 28's candidate B): reads take the
   latest copy of an item by Git history across primary and every context.
3. **Ticket reopening** (decision 28's candidate C), which needs an RFC
   change: the MVP excludes reopening.
4. ~~**A resolvable canonical add/add** of a ticket file through
   `context resolve-local` (decision 30)~~: done by vh-a22w3.
5. ~~**Split-endpoint tracking** (decision 29): advance tracking from a
   verified fetch-side read~~: done by vh-ymjt9.
6. **A contained context's stale remote branch** (decision 32, withdrawn):
   delete it, guarded by stored push evidence.
7. **C4's refused first publication:** a context's refused first push, then
   the same `item sync` request, answers `recovery_required` and publishes
   nothing (Task 12's C4 finding).
8. **Synchronization meeting a held lease** answers `internal_error`, not
   `busy` (decision 24's reading).
9. **`progress: connecting` in a local-only run** of `document promote` and
   `ticket close`.
10. **`closure::checkpoint` timing flakes:** two unit tests whose
    `ClosureRecord`s print alike failed once each under load and passed
    alone.
11. **`effective_identity`'s per-key cascade** (R-6, owner question 1).

Amended 2026-11-28 by Wave 06 Cycle 05 (vh-ssepw): Follow-up candidate 6 is delivered in part: `context cleanup` deletes the remote branch of a contained or merged context, guarded by the tip the last fetch observed, so a context whose remote branch has no tracking ref still keeps it. Wave 06 Cycle 05's known limits:

- a primary moved outside Manyhands (a person's own `git pull` or `git merge` at the root, or `conflict resolve`) records no `merged_at` and reports nothing for that range; `repo sync`, a direct close or promote and a setup's activation record `merged_at` and report no arrivals, and a direct close or promote whose work was already contained records none;
- for a fast-forward merge Git records no merge time, so `merged_at` is the committer time of the newest branch commit that changed the item's file;
- a clone that never saw the item arrive has no `merged_at` and shows `closed_at` (the reasons are at `document show`), and a poll that stopped or yielded after its move lists none of its arrivals;
- the poll cannot tell a document squashed and then moved on from an edit in progress, so such a document reads `current` or `remotely_deleted`, never `unheld`, and the skills say not to republish it;
- only a clone with the item's context can run `context cleanup`: a clone without one does not materialize a remote branch whose tip the primary holds by ancestry, and ignores it, and it materializes a squash-merged one, which then reads `merged`;
- `merged` and `unheld` are reported only for a context whose local tip equals its remote tip, read before the poll moves it, or whose remote branch is gone: a context with local commits reads `local_ahead` or `diverged`, and `context cleanup` lists those commits in `unheld`, while commits on the remote copy block the cleanup (`context_behind_remote`) until `item sync` or a poll brings them in;
- an undecidable proof keeps a ticket `closed` (its branch gone) or `current` (kept) as before, its retirement then refuses as before, and `context cleanup` answers `recovery_required`;
- a remote branch at another tip than the one observed is not deleted, and a branch that the server deleted and the forge recreated at the same tip reads as a delete not seen until the cleanup is abandoned;
- a cleanup stopped after it reserved the remote holds the repository as a stopped direct cleanup does, until the same request finishes it or `operation abandon` ends it, except while a configuration fence interrupts its row, when only the consent re-check and the guarded delete protect the branch and the item's holds stay;
- a cleanup abandoned at `remote_deleting` may or may not have deleted its remote branch, which its answer says;
- a changed publication remote or primary branch after the delete was observed leaves the cleanup answering `recovery_required` until the configuration is restored, and abandon stays refused there;
- the warning line of `poll once` reads the checkout when the CLI renders the answer, and `repo inspect` warns only for a repository whose registry records a publication remote or which has a pending setup;
- a remote setup branch that survives its merge is left on the remote, and a declined new document's published context still has no ending.
