---
name: manyhands-factory
description: "Use when working with the Manyhands factory, the dispatcher that gives tickets in queues to agents running in sandboxes: reading, writing or approving its definitions (the workflow, queue and agent files under .manyhands/factory), its local settings, setting it up, checking it, running or stopping it, or when a command answers platform_unsupported, factory_running, sandbox_unavailable, pull_request_mode or invalid_configuration."
---

# The factory

Read the [overview](../manyhands-overview/SKILL.md) first. Who runs what is in [autonomy](../manyhands-overview/references/autonomy.md); input files, `--request-id` and the main checkout root are in [CLI conventions](../manyhands-overview/references/cli-conventions.md); codes are in [errors and exit codes](../manyhands-overview/references/errors-and-exit-codes.md). Tickets, their `queue` and `priority`, and approving by status are in [tickets](../manyhands-tickets/SKILL.md); comments are in [comments](../manyhands-comments/SKILL.md); publishing is in [sharing and sync](../manyhands-sharing-and-sync/SKILL.md); keys and host fingerprints are in [keys and hosts](../manyhands-keys-and-hosts/SKILL.md). This skill says only what is specific to the factory.

This skill is for a build with the factory (Wave 07). An older build has no `agent`, `queue` or `factory` verb: if a verb is missing, say so to the person and stop. The factory runs only on Linux: on another system `factory setup`, `factory check`, `factory login` and `factory run` answer `platform_unsupported`, and the rest of the verbs work.

If your own prompt says "Factory mode", you are a worker the factory started, not the person's agent: follow the `working-on-a-ticket` skill's section "Factory mode" (`.agents/skills/working-on-a-ticket/SKILL.md`) and nothing else, and use none of this skill's commands.

## What the factory is

- **Definitions** are files in the repository, committed on the primary branch: `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/<name>.md`. They say which statuses a ticket moves through, which queues exist, and which agent takes which tickets. Only what is published on the primary and approved on the factory's machine runs.
- **Local settings** are `factory.toml` in the factory directory, never committed: the operator, the repositories to serve, the agents that run on this machine and their workers, and limits. The factory directory is the one `MANYHANDS_FACTORY_DIR` names, else `manyhands-factory` under the platform's local data directory. It also holds the factory's own store, its own Manyhands data directory (`data/`), a clone of each repository (`clones/<name>/`, unless its `[[repository]]` table gives a `path`, or it has no `path` and the factory is started from a checkout of it: then that directory is the clone), each worker's folders, the harnesses' logins and the logs.
- **Workers** are runs of a harness (Claude Code, Codex, OpenCode or a program of your own) that the dispatcher starts for one ticket in a sandbox. The sandbox hides the person's home folder, keys, ssh-agent and the host's local services; `factory check` probes each.
- **The dispatcher** is `factory run`, one per machine, in the foreground. It polls the clones, chooses tickets by the agents' `take` conditions, starts workers, checks what each run changed, publishes the ticket's branch, and acts on the status the run left: `notify` tells the ticket's person, and `close` closes the ticket after its approval check. A worker publishes nothing and closes nothing itself.

## Definitions

A repository opts in by committing `.manyhands/factory/`. A definition file is read from Git objects at a branch tip: a regular file, valid UTF-8, at most 256 KiB. Another path under `.manyhands/factory/` is reported and invalidates nothing.

### `workflow.toml`

| Key | What it holds |
| --- | --- |
| `statuses` | Required: a non-empty list of the statuses a ticket may have, none twice. |
| `approval` | Required: the one status, from `statuses`, that only a person sets. |
| `reserved_statuses` | A list of more statuses only a person sets; an agent's `may_set` may name none of them or the approval status. |
| `reserved_fields` | A list of ticket fields only a person changes. `queue`, `assignee`, `worker` and `worker_since` always are. |
| `serves` | A list of other repositories, by SSH URL, that this set also governs (a hub). |
| `[[queue]]` | One table per queue: `name` and `owner`, the person to tell about a ticket in the queue that has no assignee, as `Name <address>`. |
| `[actions]` | A status and `"notify"` or `"close"`. `close` goes on at most one status, never a reserved one. |

An unknown key is a problem, and a workflow with a problem makes its whole set invalid: none of its agents run. Every problem is reported with its location and a code, such as `unknown_key`, `missing_key`, `invalid_value` or `unknown_status`.

### `agents/<name>.md`

The file's name is the agent's name, matching `^[a-z][a-z0-9-]{0,63}$`. Front matter, then the prompt:

| Key | What it holds |
| --- | --- |
| `harness` | Required: `claude`, `codex`, `opencode` or the name of a `[harness.<name>]` table in `factory.toml`. |
| `model` | The model the harness is asked for; leave it out for the harness's own default. |
| `may_set` | The statuses the agent may move a ticket to, from the status it had when the run began. Absent or empty means none. Each is in `statuses` and not reserved. |
| `take_status` | Optional. The status the dispatcher sets, in the same commit as the worker record, when it takes a ticket for this agent, so that a ticket being worked reads that status from outside while the run is on. It must be in `statuses`, not reserved (so never the approval status) and in the agent's `may_set`. Absent means a take leaves the status. A take never moves a ticket off the approval status or another reserved one, whatever the key says. `agent save` keeps the key but does not set it: edit the file. A build that does not know the key refuses the agent file as `unknown_key`. |
| `take` | Required: a non-empty list of alternatives. A ticket is taken when it matches any one alternative, and an alternative matches when every condition in it holds. |

A condition that takes a list means "any of". The conditions:

- `queue`, `status`, `type`, `project`, `team` and `assignee`: lists of text. `status` names only statuses from the workflow.
- `no_assignee: true`, which does not go with `assignee`; `priority`, a list of whole numbers.
- `readiness: ready`, the only value, and what every alternative means anyway.
- `metadata`: a non-empty mapping of a ticket's own front-matter key to a text, number or boolean, compared as text. A key Manyhands owns is refused.
- `person_commented_since: true`: the dispatcher has seen a person's comment on the ticket since this agent's last run on it.
- `changed_since: <agent>`: the dispatcher has seen a change to the ticket's own work on its branch since that agent's last run on it: a path other than the ticket's `ticket.md` and its comments. A commit that only merges the primary into the branch does not count.

Whatever `take` says, the dispatcher never takes a ticket that is in no queue, blocked, closed or closing. An unknown key anywhere is a problem, so a misspelled restriction cannot be dropped silently. An invalid agent stops only itself.

The prompt is everything after the closing `---` line, and it is not blank. It can use `{ticket}`, `{slug}`, `{title}`, `{repo}`, `{worktree}`, `{agent}` and `{worker}`, which the dispatcher fills in for each run; `{{` and `}}` are literal braces, and any other brace is the problem `invalid_placeholder`.

### Read definitions

```sh
manyhands-cli --json agent list --repo <repo-root>
manyhands-cli --json agent show --repo <repo-root> --name <NAME>
manyhands-cli --json agent check --repo <repo-root>
manyhands-cli --json queue list
manyhands-cli --json queue show --name <QUEUE>
```

`agent list`, `agent show` and `agent check` read the repository's local primary branch and say for each file whether it matches the published primary, which is what the factory runs; `agent check` reports every problem and which sources govern the repository. `agent show` returns `data.observation`, the token `agent save` needs. `queue list` and `queue show` take no `--repo`: they read every registered repository, and `queue show` gives a queue's open tickets in ready order, by priority and then oldest first, with its owners.

### Write definitions

| Verb | Required | Optional |
| --- | --- | --- |
| `agent add` | `name`, `harness`, `take`, `body` (the prompt) | `model`, `may_set` |
| `agent save` | `name`, `observation` (from `agent show`) | `harness`, `model`, `may_set` (each also `null` to clear for `model` and `may_set`), `take`, `body`: a member you send replaces the file's |
| `queue add` | `name`, `owner` | none |
| `queue save` | `name`, `owner` | none |

In the input, `take` is a list of closed objects, one for each alternative, whose members are the conditions above (a `metadata` condition is a list of `{key, value}` objects). Mint a new `--request-id` for every write, and keep the `--input` file in a temporary directory outside the repository.

```json schema=agent_add
{
  "name": "reviewer",
  "harness": "claude",
  "model": "sonnet",
  "may_set": ["review_passed", "changes_requested"],
  "take": [
    {
      "queue": ["implementation"],
      "status": ["review_ready"],
      "readiness": "ready"
    }
  ],
  "body": "You are the reviewer in this project's factory: agent {agent}, worker {worker}.\n\nReview ticket {slug} ({ticket}) in {repo}. Your working directory is the ticket's worktree, {worktree}."
}
```

```sh
manyhands-cli --json --non-interactive agent add --repo <repo-root> --input agent.json --request-id <REQUEST_ID>
```

```json schema=agent_save
{
  "name": "reviewer",
  "observation": "<OBSERVATION>",
  "model": null,
  "may_set": ["review_passed"]
}
```

```sh
manyhands-cli --json --non-interactive agent save --repo <repo-root> --input save.json --request-id <REQUEST_ID>
```

```json schema=queue_add
{
  "name": "review",
  "owner": "Ada Lovelace <ada@example.com>"
}
```

```sh
manyhands-cli --json --non-interactive queue add --repo <repo-root> --input queue.json --request-id <REQUEST_ID>
```

```json schema=queue_save
{
  "name": "review",
  "owner": "Grace Hopper <grace@example.com>"
}
```

```sh
manyhands-cli --json --non-interactive queue save --repo <repo-root> --input queue-owner.json --request-id <REQUEST_ID>
```

- Each write commits exactly one file to the primary branch and publishes nothing; `repo sync` publishes. It needs the primary branch checked out and its own file unchanged in the working tree; uncommitted changes to other paths neither block it nor enter its commit. `--prepare` and `--confirm` answer `not_confirmable`: there is no preview.
- An agent file is written whole, in the key order `harness`, `model`, `may_set`, `take_status`, `take`, then the body, so comments in its front matter do not survive an `agent save`. `queue add` and `queue save` edit only that queue's `[[queue]]` table and keep every other byte of `workflow.toml`.
- `queue add` and `queue save` need a `workflow.toml` at the primary: `queue add` answers `path_not_found` until one exists. No command writes the rest of the workflow (`statuses`, `approval`, `reserved_statuses`, `reserved_fields`, `serves`, `[actions]`) or a first `workflow.toml`: the person writes and commits it, and `repo sync` publishes it.
- A write in a pull-request repository answers `pull_request_mode`. Read verbs work there.
- The answer's `data` is a `definition_write`: `path`, `name`, `change` (`added` or `changed`), the file's `digest` and `approval`, which says what the write did about approval, below.

## Approval

The factory runs only the version of each definition file that the operator approved on its machine, so a pulled or hand-edited file waits. A different digest at the published primary pauses the agents that file affects and tells the operator, until it is approved.

- `factory approve` lists every definition file that waits, each with its source, path, `digest`, and a diff against the approved version. It is a read, and you run it alone.
- `factory approve --digest <DIGEST>` approves exactly the content the listing showed. It is the person's: show the person each diff, give them the command with the digest, and never run it yourself, even after an OK. A digest that is not 64 lowercase hexadecimal characters answers `invalid_input`, a second approval answers `already_applied`, and a file that changed since the listing answers `external_change` and approves nothing.
- **A definition write approves what it wrote** when the machine holds a factory directory and the file the write replaced was absent or was the approved version. The answer's `approval` is then `recorded`. It is `waiting` when the replaced file was not the approved version (a pulled change nobody reviewed, so `factory approve` still shows the whole difference), `not_applicable` when the machine has no factory directory (the file waits for `factory approve` on the factory's machine), and `unrecorded` when the store could not be written (the commit stands). This is why `agent add`, `agent save`, `queue add` and `queue save` are show-then-wait: on the factory's machine, the write and its `repo sync` put a file live that nobody else has reviewed. Say which file you will write and what it changes, and wait for the person's OK.
- Between a write and its publication, a running dispatcher sees the older published version as waiting and pauses the agents that file affects, until `repo sync`.
- A person's own commit of a definition file is not approved by being committed: it waits for `factory approve`.

## This project's workflow, as an example to copy

This repository's own factory is the workflow that its prompts and skills assume. Its files are `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/implementer.md`, `reviewer.md` and `closer.md`; read them there and copy what fits.

| Workflow | |
| --- | --- |
| Statuses | `open`, `implementing`, `waiting`, `review_ready`, `changes_requested`, `review_passed`, `merge_approved`, `done` |
| Approval | `merge_approved` |
| Reserved | `priority`, with `queue`, `assignee` and the worker record always |
| Queue | `implementation`, owned by `Vince Hodges <vince@imbas.ca>`, who is told about a ticket in it with no assignee |
| Actions | `waiting` and `review_passed` notify; `done` closes |
| `serves` | none |

| Agent | Harness, model | May set | Takes, from the `implementation` queue |
| --- | --- | --- | --- |
| `implementer` | `claude`, `sonnet` | `implementing`, `waiting`, `review_ready`; `take_status` `implementing` | `open`, `implementing` and `changes_requested`; `waiting` once the dispatcher has seen a person's comment since this agent's last run on it |
| `reviewer` | `opencode`, `openai/gpt-6.1-sol` | `review_passed`, `changes_requested` | `review_ready` |
| `closer` | `claude`, `sonnet` | `done`, `changes_requested` | `merge_approved` |

A ticket goes `open`, `implementing` (or `waiting`, when the implementer needs a person), `review_ready`, `review_passed`, then a person sets `merge_approved`, the closer checks and sets `done`, and the dispatcher closes the ticket. Each prompt names the role, the ticket, the worktree, `AGENTS.md`, the `working-on-a-ticket` skill's "Factory mode" by its path, and a signature line the agent ends each comment with. The workflow file, whole:

```toml
statuses = [
  "open",
  "implementing",
  "waiting",
  "review_ready",
  "changes_requested",
  "review_passed",
  "merge_approved",
  "done",
]
approval = "merge_approved"
reserved_statuses = []
reserved_fields = ["priority"]

[[queue]]
name = "implementation"
owner = "Vince Hodges <vince@imbas.ca>"

[actions]
waiting = "notify"
review_passed = "notify"
done = "close"
```

And the implementer, whole:

```markdown
---
harness: claude
model: sonnet
may_set: [implementing, waiting, review_ready]
take_status: implementing
take:
  - queue: [implementation]
    status: [open, implementing, changes_requested]
    readiness: ready
  - queue: [implementation]
    status: [waiting]
    readiness: ready
    person_commented_since: true
---
You are the implementer in this project's factory: agent {agent}, worker {worker}.

Work on ticket {slug} ({ticket}), "{title}", in the repository {repo}. Your working directory is the ticket's worktree, {worktree}.

Read AGENTS.md there, then follow .agents/skills/working-on-a-ticket/SKILL.md, section "Factory mode", as the implementer. End every comment you add with the line: — {agent}, {worker}
```

## Local settings: `factory.toml`

`factory setup` writes a commented template when there is no `factory.toml`, and answers `invalid_configuration` until the person fills it in; every line of the template says its range and default. The file is read once, when `factory run` starts, so an edit takes effect at the next start. An unknown key, a missing required key, a value of the wrong type or outside its range is a problem, reported with its key and a code (`unknown_key`, `missing_key`, `wrong_type`, `out_of_range`), and the file then acts on nothing.

| Key | What it holds |
| --- | --- |
| `operator` | Required: the person the notices and questions are for, as `Name <address>`; never an address at `manyhands.invalid`. |
| `notify` | The program and arguments run once for each person told. Without it, notices go to the log and the events. |
| `poll_interval_seconds` | Seconds between polls, 60 to 86400; 300 when absent. |
| `run_timeout_minutes` | Minutes a run may go on before it is ended, 1 to 1440; 180 when absent. |
| `max_runs` | Runs a ticket may have, counting those that made no commit, before it is marked stuck, 1 to 1000; 15 when absent. |
| `rate_limit_backoff_minutes` | Minutes a worker begins no run after a rate limit, 1 to 1440; 30 when absent. |
| `sandbox_paths` | Absolute folders besides the system's that a worker's sandbox may read, such as a toolchain. Not the factory directory, Manyhands' data directory, the home folder or a folder with credentials in it. |
| `nix_daemon` | Whether a worker's sandbox may reach the Nix daemon, so that a harness can run `nix build`; false when absent. |
| `[[repository]]` | One table for each repository served, at least one: `name` (lower case letters, digits and `-`, starting with a letter; it is the clone's folder under `clones/`) and `url` (an SSH URL), and optionally `path`, the absolute path of an existing clone for the factory to work in (for example the checkout the person started it from: the dispatcher's polls then keep it current, and one copy of the open items is on disk). Without a `path`, a repository works in the directory the command was started from, and `factory run` prints a warning to stderr that it does (not with `--json`, whose stderr stays empty). Two repositories cannot share that directory: a file in which they would is refused as `invalid_sandbox_path` at the later one's `path`, so every repository after the first needs a `path`. The same checks apply to it as to `clones/<name>`: a real directory with its own `.git`, not a link, its publication remote the table's URL. The clone is the factory's, so the person does not work in it. It still holds a worktree for each open item. |
| `[agents.<agent>]` | One table for each agent that runs on this machine, named as its file is: `workers`, the names of its workers. A worker's name starts with a letter, holds letters, digits, spaces, `.`, `-` and `_`, is at most 64 bytes and is unique across all agents; `Manyhands Factory` is the dispatcher's. A name goes into the paths of its folders, so prefer one without a space. |
| `[harness.<name>]` | `claude`, `codex` and `opencode` are built in and need no table; a table of one of those names changes only the keys it sets. Any other name is a harness of your own and needs a `command`. Further keys: `model_args`, `environment`, `rate_limit_patterns`, `login_refused_patterns`, `home_sources`, `rewrite` and, for your own harness, `login`. |

`nix_daemon = true` has a cost: a user the Nix daemon trusts is as powerful as root over Nix builds. `factory run` refuses to start (`sandbox_unavailable`) and `factory check` fails when the dispatcher's user is trusted, or the daemon does not say. The factory is meant to run as an account the daemon does not trust. Leave the key off unless a harness needs Nix.

A worker cannot start a sandbox of its own that uses the network, and no setting gives it one: no Manyhands sandbox that uses the network can start inside a worker's (sandboxes without network do nest). The real-sandbox tests' shared start check needs one, so they all skip in a worker, which runs tests with `MANYHANDS_REQUIRE_SANDBOX=0`.

## Operating the factory

| Command | Does | Who runs it |
| --- | --- | --- |
| `factory setup` | Creates the factory directory and the template, adopts each repository's clone, asks for consent at the host fingerprint and the CI rule, selects the key. | The person, at their terminal. |
| `factory login` | Signs a harness in, at the terminal and in a login sandbox, and keeps its login for the factory's runs. | The person, at their terminal. |
| `factory check` | Starts a scratch worker's sandboxes and reports each check. | You, alone. |
| `factory run` | Runs the dispatcher until it is stopped. | The person. |
| `factory run --dry-run` | One tick that shows what each worker would take, starts no run and tells nobody. | You, alone. |
| `factory status` | Shows the repositories, workers, pauses and why, notices and marked tickets. | You, alone. |
| `factory follow` | Prints a run's log and follows it as it grows. | You, alone. |
| `factory stop` | Asks the running dispatcher to stop. | You, after showing the person and waiting. |
| `factory clear` | Records a request to clear a ticket's flag, park or stuck mark. | You, after showing the person and waiting. |
| `factory abandon-close` | Ends a close the dispatcher stopped after its checkpoint, without merging what moved, and puts the factory's clone back to its published tips. Without `--confirm` it only shows what it would do. | You show it alone; with `--confirm`, after showing the person and waiting. |
| `factory resume` | Lifts the pause that a refused login put on a harness's agents. | You, after showing the person and waiting. |
| `factory approve` | Lists what waits for approval; with `--digest`, approves it. | You list; the person approves. |

```sh
manyhands-cli factory setup --key <path-to-private-key>
manyhands-cli factory login --harness <name>
manyhands-cli --json factory check
manyhands-cli factory run
manyhands-cli --json factory run --dry-run
manyhands-cli factory run --once
manyhands-cli factory run --until-idle
manyhands-cli --json factory status --id <ITEM_ID>
manyhands-cli factory follow --worker <name>
manyhands-cli --json factory stop --now
manyhands-cli --json factory clear --id <ITEM_ID>
manyhands-cli --json factory abandon-close --id <ITEM_ID> [--confirm]
manyhands-cli --json factory resume --harness <name>
manyhands-cli --json factory approve
manyhands-cli --json factory approve --digest <DIGEST>
```

None of these takes `--repo`: the factory verbs work on the factory directory, and `factory approve` over the repositories registered in the factory's own data directory.

- **`factory setup`** prints, for a repository whose `clones/<name>` is missing, the `git clone` command for it; the person runs it, and setup adopts the clone after checking that it is a plain Git working directory, on its primary branch and clean, with its publication remote named by `factory.toml`'s URL. It asks on the terminal device even with `--json`; with no terminal or with `--non-interactive` it leaves the repository waiting. It is safe to run again, and it never replaces a host's pin. `--key` is the private key file the factory registers and selects.
- **`factory check`** says `ok`, `failed`, `missing` or `skipped` for each check, with a reason in plain words: the sandbox's tools and probes, then `harness:<name>` and `login:<name>` for each harness, `key`, and `definitions:<name>` for each repository. Before setup it creates nothing, and `key` and `definitions:<name>` are `skipped`; after setup it opens the factory's registry and store as `factory status` does, which migrates a registry an older build wrote, so run it with the build that runs the factory. `ready` is true when every sandbox check is `ok`, at least one harness has every one of its own checks `ok`, and, once set up, `key` is `ok` and at least one `definitions:<name>` is `ok`. A passphrase key that ssh-agent does not hold reads `ok`, and says that `factory run` will ask for the passphrase once, at its terminal.
- **`factory run`** takes at most one of `--dry-run`, `--once` (stop after one run that reached the host has ended) and `--until-idle` (stop when nothing is left to do), and prints one line for each event, or one JSON object with `--json`. A key's passphrase is asked for once, at the first tick, on the terminal device, or taken from ssh-agent; a key it cannot use stops the dispatcher. Starting it is the operator's standing consent to publish what the factory does, so it is never yours, even after an OK. A dry run takes the machine's lock too, so while a dispatcher runs it answers `factory_running`: use `factory status` then.
- **`factory stop`** asks the running dispatcher to stop: it lets the runs in progress finish and exits as soon as the last one has ended and its work is published, not at the next tick; `--now` also ends the runs in progress, each with a grace of 60 seconds, and then exits the same way. A run a stop ends keeps its ticket and the worker's record, so after a restart that worker takes the ticket again, even ahead of a more urgent one; a stop does not free a worker for other work. It answers when the request is written, with `already_applied` when no dispatcher runs.
- **`factory clear --id <ticket>`** lists what can be cleared of that ticket and records one request, which the running dispatcher carries out at a later tick: it answers when the request is recorded, not when it is carried out, and with `already_applied` when nothing can be cleared. A conflict that parked a ticket is resolved by the person in the ticket's worktree in the factory's clone, and `factory clear` then asks the dispatcher to look again. The clone's own `user.name` and `user.email` are the factory's, so the person gives their own identity on the command line of the merge and of any other commit the resolution makes, for example `git -c user.name='<name>' -c user.email='<email>' merge <ref>`, or the commit is recorded under the factory's name (`Manyhands Factory <noreply@manyhands.invalid>`) and a person's act reads as the factory's.
- **`factory abandon-close --id <ticket> [--confirm]`** is the way out for a close the dispatcher stopped after its checkpoint (the `close:` notice told the operator once). That close left its closure operation unfinished in the factory's registry, and `operation resume` there would finish it as a person's close, merging the primary as it now stands with no approval check. This ends the operation instead, without merging what moved, and puts the clone's ticket branch and primary back to the tips the close was prepared against; it deletes no commit and publishes nothing. Without `--confirm` it shows what it would do and changes nothing. It takes the dispatcher's lock, so it answers `factory_running` while a dispatcher runs: stop it first. It refuses with `external_change` when a ref stands where the close did not put it or a worktree has uncommitted changes, and answers `already_applied` when no close is left to abandon or the closure reached the published primary. The one exception is a close stopped only at its cleanup after the primary was published, because a person pushed to the ticket's published branch while it ran (the ticket is closed on the published primary, and `operation resume` stops again on that push): with that publication proven the verb ends the record, moves no ref, and answers `cleanup_only` true with `kept_commits`, the commits on the published ticket branch that main does not hold (most likely a comment added while the close ran; the clone's last sight of the branch, so `poll once` first for a fresh one). Nothing deletes them: file a new ticket for what they say, or merge the branch into main by hand. The clone's local branch and worktree of the ticket stay: `context retire` refuses them (`external_change`) while the published branch holds commits the clone's branch lacks, so a person removes them in the factory's clone. That stopped cleanup holds nothing (`poll once` and writes go on), so there is no urgency, and no `merge_approved` is needed again. Any other cleanup stop is still `already_applied`: `operation resume` finishes it if no person pushed. It writes no ticket: the ticket stays at the status the close was sent at, which no worker takes when no agent's `take` names that status, and the person approves it again by setting `merge_approved` on the published branch. The notice of the stopped close is withdrawn, and the next close of the ticket tells its own.
- **A refused login.** A run whose harness's error event matches the harness's `login_refused_patterns` (a 401, an expired token) ends `login_refused`: it counts for nothing, writes no backoff and marks no ticket stuck, and every agent of that harness is paused (`factory status` shows `login_refused` for each, and the operator is told once, naming the harness). The pause ends at the next `factory login --harness <name>` that keeps a login, or at **`factory resume --harness <name>`**, which lifts it without signing in (for a provider's outage, or a refusal that was false) and answers `already_applied` when the harness is not paused. A worker can forge its harness's error event, which pauses only the agents of its own harness until the person signs in or resumes; that is all it can do. Signing in is the person's; show the person before you resume, since the agents then start runs again.
- **`factory status`** and **`factory follow`** write nothing. `factory follow` goes on until the run it follows has ended, or until no dispatcher runs and the log has not grown for 10 seconds.

## A person's part

The factory works only on what a person puts in front of it, and only a person approves. Each of these is saved and published from the person's own clone of the repository, not in the factory's.

1. **Put a ticket in a queue.** `ticket save` it with `queue` (and `priority`, a smaller number being more urgent) and a status an agent takes, such as `open`, then `item sync` it. The dispatcher sees it at its next poll. A blocked ticket is not taken.
2. **Answer a `waiting` ticket.** The implementer sets `waiting` when it needs a choice or an answer, and the person is told. A `comment add` with the answer saves and publishes the ticket's branch. The implementer takes the ticket again once the dispatcher has seen that comment, a comment by a person and not by the factory.
3. **Approve.** When the reviewer has set `review_passed`, the person looks at the branch, then `ticket save`s the approval status (`merge_approved` here) and `item sync`s. The closer then checks the branch and sets `done`, and the dispatcher closes the ticket, but only if its approval check holds: the approval must be a person's, published, and the ticket's branch must equal the approved commit merged cleanly with the primary since, apart from the ticket's fields and its comments. A later change to the branch voids the approval, and moving the status away revokes it; a void approval hands the ticket back with the reason, and the person is told. Set the approval status only when the person has said, about this ticket, that they approve the branch as it stands. A worker cannot set it.
4. **Retire the closed ticket.** Once the factory has closed a ticket, your clone still holds its old local branch and worktree, and `ticket show` and `comment list` there give what you last saved (`merge_approved`), without the closer's comment. Only `closure` reads `closed` from main. A read of such a ticket answers the problem `retire_pending`. Retire it with `poll once --retire-completed`, or `context retire --kind ticket`; the desktop does it itself.

## Rules

- Never run Git, or anything else, in a worker's folder or in the factory's clones. The one exception is the person's resolution of a park, in that ticket's worktree in the clone, which is never the agent's: you do not do it, and the person runs each of its commits with their own identity (`git -c user.name='<name>' -c user.email='<email>' …`), never the clone's, and `factory clear` then asks the dispatcher to look again. The dispatcher checks each clone at every tick and skips a repository whose clone changed (`clone_changed`), and a worker's folder is rebuilt for each run.
- Never register the factory's clones in your own data directory. The factory has its own, `data/` in the factory directory, and its clones are the dispatcher's.
- Never approve a definition, start the dispatcher or sign a harness in for the person, and never set the approval status unless the person has said, about this ticket, that they approve the branch as it stands. Never ask for or type a passphrase or a harness token.
- Never work around `pull_request_mode` by editing a definition file by hand on the primary.
- The factory runs on Linux only.

## Codes you will meet

| Code (exit) | Meaning and next step |
| --- | --- |
| `platform_unsupported` (3) | `factory setup`, `check`, `login` or `run` on a system that is not Linux. Nothing was read or written. Tell the person; `factory status`, `stop`, `follow`, `clear` and `approve` and the `agent` and `queue` verbs work. |
| `factory_running` (3) | `factory setup` or `factory run` while a dispatcher already runs on this machine. Nothing changed. `factory status` shows it; `factory stop` (show the person, wait) or leave it running. |
| `sandbox_unavailable` (3) | `factory run`, not `--dry-run`, on a machine whose sandbox cannot start: a tool (`bwrap`, `pasta`, `ip`) is missing, `nix_daemon = true` for a user the daemon trusts, a `sandbox_paths` entry is missing or refused, or a check failed. `data.reason` names it. Run `factory check`, tell the person, and leave the fix to them. |
| `pull_request_mode` (3) | `agent add`, `agent save`, `queue add` or `queue save` in a repository that works by pull requests. Nothing was written. Changing the mode is the person's decision (`remote select`); never edit the files by hand instead. |
| `invalid_configuration` (3) | `factory.toml` has problems (`data` lists each key and code) or is still the unfilled template, or a definition write found the repository's committed configuration invalid. Nothing ran. Show the person the problems; `factory.toml` is theirs to fix. |
| `invalid_path` (2) | The factory directory (`MANYHANDS_FACTORY_DIR`, or the default) cannot be used: it is empty, a link, not a folder, or open to its group or others. Tell the person; setup makes it with mode 0700. |
| `path_not_found` (2) | `queue add` or `queue save` with no `workflow.toml` at the primary, `agent save` of an agent that has no file, `queue save` of a queue it does not have, or `factory approve --digest` with no factory directory. Read first with `agent list`; a first `workflow.toml` is the person's to write. |
| `host_approval_required` (3) | `factory setup` needs consent at a host fingerprint (a `confirmation_required` is the CI rule's) and cannot ask: no terminal, or `--non-interactive`. Hand `factory setup` to the person at their terminal. |
| `host_replacement_required` (3) | `factory setup` found a host pinned to another key and never replaces a pin. Hand it to the person: [keys and hosts](../manyhands-keys-and-hosts/SKILL.md). |
| `unlock_required` (3) | A step needs a passphrase key and there is no terminal, and ssh-agent does not hold it. Hand the step to the person at their terminal, or ask them to load the key into ssh-agent. `factory check`'s `key` says which. |
| `already_applied` (0) | A repeat that changes nothing: a definition write of what the file already holds, `factory stop` with no dispatcher running, `factory clear` with nothing to clear, `factory abandon-close` with no stopped close left, `factory resume` of a harness that is not paused, or a second `factory approve --digest`. Nothing to do. |
| `invalid_input` (2) | A missing or unknown member, a wrong type, or a definition with a problem its base did not have (an unknown status, an empty list, a reserved status in `may_set`). Rerun without `--json` to read it. |
| `external_change` (3) | `agent save`'s `observation` is stale, or the primary moved. Run `agent show`, merge, save again with a new request ID. |
| `wrong_branch` (3), `worktree_not_clean` (3) | A definition write needs the primary checked out and its own file unchanged in the working tree. Tell the person; do not discard what they changed. |
| `occupied_path` (2) | `agent add` of a name whose file has other content, or `queue add` of a queue that has another owner. Use `agent save` or `queue save`. |
