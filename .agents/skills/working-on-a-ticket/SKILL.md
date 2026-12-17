---
name: working-on-a-ticket
description: Use when told to work on a Manyhands ticket by ID ("work on ticket <id>"), or when resuming a ticket that may already be in progress, waiting for the owner, or in review.
---

# Working on a Ticket

Take one ticket from open to an open PR, across as many runs as it takes. A
run often starts cold, from nothing but "work on ticket <id>". The ticket's
status, its comments, the ticket branch and the PR are the only memory. So
every run:

1. works out where things stand;
2. does the next piece of work;
3. leaves everything committed and pushed;
4. ends with one line saying where it stopped.

This is the ticket-sized variant of `implementing-a-cycle`. AGENTS.md
governs, including its test regime. Formats for comments, the reviewer brief
and the PR body are in
[references/formats.md](references/formats.md).

## Choose the operating mode

**Normal mode:** follow the shared
[Manyhands operations](../implementing-a-cycle/references/manyhands-operations.md)
reference. Load `manyhands-overview` first, `manyhands-finding-work` for ticket
reads, `manyhands-tickets` for status saves and closure, and
`manyhands-comments` for reads and checkpoint comments. Use
`manyhands-sharing-and-sync` for publication and `manyhands-recovery` for
blocked or partial operations. Writes run from the registered main checkout,
not the ticket worktree. If registration or a command is missing, pause for
the owner; do not silently switch to manual edits or enable a repository.

**Factory mode, only when your prompt says "Factory mode":** you are a worker
the project's factory started on one ticket, in a sandbox with its own clone.
Follow "Factory mode" below and nothing else in this file. It names your role
(`implementer`, `reviewer` or `closer`) and says what you do.

## 1. Orient, every run

Read these four things:

- the ticket (`manyhands-finding-work`);
- its comments, newest last (`manyhands-comments`);
- the ticket branch log;
- the PR: `gh pr view manyhands/ticket/<id> --json number,state,url,comments,reviews,commits`.
  A non-zero exit with "no pull requests found" means there is no PR yet.

| State | Do |
| --- | --- |
| `closed_at` is set | Stop: `closed`. |
| PR merged but the ticket is not closed | Pause (§5). |
| `waiting` | Look for an owner answer newer than your question. If there is one, set `implementing` and resume. If not, stop: `waiting`. |
| `review_ready`, and the owner approved | Close the ticket (§7). |
| `review_ready`, with new PR feedback | Set `implementing`, address it (§4–7), then return to `review_ready`. |
| `review_ready`, with nothing new | Stop: `review_ready PR #n`. |
| `implementing` | Resume after the last checkpoint comment. |
| anything else, e.g. `open` | Start (§2). |

**Owner input** comes from three places:

- the chat, if the owner is watching;
- a ticket comment from a person. An agent signs its comments with a
  `noreply@` address, for example `<noreply@anthropic.com>`. Any other
  comment, including one with no `created_by`, is from a person;
- a PR comment. The `gh` account is the owner's, and you never post PR
  comments, so any comment there is from a person.

"Newer" means a later `created_at` for a ticket comment, or a later
`createdAt` for a PR comment. An answer given in chat leaves no record, so
write one: a ticket comment that quotes it. An answer that is already a
ticket comment needs nothing more; cite its ID in your next comment.

**Approval:** GitHub does not let the owner approve their own PR, so approval
is an explicit statement such as "approved", in one of those three places.
It counts only if it is newer than the PR's last commit. When finding that
commit, skip commits that only add comments from a person: the owner's
comment reaches the branch in a commit of its own, a little newer than the
comment, and that commit changes nothing to approve. A comment that is
ambiguous, or that asks for anything, is feedback, not approval.

Before any run changes anything, and that includes resume runs:

1. Check the worktree for uncommitted changes. New comment files from the
   owner are expected: commit them with your next commit. If you find any
   other change that no comment explains, pause, because another session may
   be working on the ticket.
2. Fetch, and merge `origin/main`, following
   [the preflight](../implementing-a-cycle/references/worktree-preflight.md).
   Never rebase.

## 2. Gate before starting

- **Dependencies:** for each ID in the ticket's `deps`, run
  `git show origin/main:.manyhands/tickets/<dep>/ticket.md`. If that file is
  missing from main, or has no `closed_at`, stop: `blocked by <dep>`. Leave
  the status as it is.
- **Size:**
  - Bounded work whose expected behavior the ticket states: go on.
  - A choice between behaviors, a contract change or a new mechanism: pause,
    and suggest `planning-a-cycle`.
  - A Cycle ticket with an approved plan: follow its tasks in order.
- **Worktree:** use the existing one. If it is missing in normal mode, inspect
  `ticket show` and use `manyhands-tickets` to establish the existing ticket's
  context with an appropriate save; never create a duplicate ticket or a manual
  branch/worktree. If the context cannot be restored safely, pause.

## 3. Start

Set the status to `implementing` with `manyhands-tickets`. Commit intended
implementation changes before adding a start comment with `manyhands-comments`:

- the base SHA;
- the plan as steps;
- for each acceptance item, the test that will prove it.

Check the resulting branch and publication state, then push any remaining
authorized ticket-branch commits. `comment add` itself saves and publishes.

## 4. Implement, test first

- **Each step:** write the test that reproduces the defect or pins the
  behavior, watch it fail, then make it pass.
- **Checkpoints:** commit and push after every step, so a run that is cut off
  loses at most one step. Add a checkpoint comment at milestones.
- **Testing:** between steps, only the tests a step wrote or changed, by
  exact name. Once, at review-ready, the local CI tier and the area's own
  tests from AGENTS.md's table, by its filters:
  ```sh
  devenv shell -- cargo fmt --check
  devenv shell -- cargo check --all-features --locked
  devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
  devenv shell -- sh scripts/check-toolchain.sh
  devenv shell -- sh scripts/check-cli-no-gpui.sh
  devenv shell -- cargo test --locked --test e2e
  devenv shell -- cargo test --all-features --locked --test <target> <filter>
  ```
  - Use `--lib <filter>` for library unit tests.
  - For desktop changes, also run the desktop release lint,
    `devenv shell -- cargo clippy --locked --features desktop --bin manyhands -- -D warnings`.
  - Never run the full suite, and never dispatch Build or Regression. A
    rerun of a flaky CI run, once, as AGENTS.md allows, is not a dispatch.
- **Scope:** keep to the ticket. List anything out of scope that doesn't
  block as a proposed follow-up. Don't fix it, and don't file tickets.
- **Commit messages:** follow the repo's style (`fix: …`, `test: …`,
  `chore: …`) and end with the Co-Authored-By trailer.

## 5. Pause when it needs the owner

Pause for:

- a change to the ticket's expected behavior, a contract or the scope;
- a new dependency;
- edits outside the ticket's area, or in files another active ticket owns;
- a blocking defect found elsewhere;
- anything destructive or irreversible;
- a failure you cannot explain after two honest attempts.

To pause:

1. Commit the work done.
2. Set the status to `waiting`.
3. Add a question comment.
4. Push, then stop: `waiting`.

Don't guess your way past the question, and don't work around it.

## 6. Review

1. Review the whole branch yourself, `git diff origin/main...HEAD`, against
   the acceptance criteria.
2. Dispatch a fresh independent reviewer with the brief in the reference.
3. Check each finding against the code before acting on it.
4. Fix, then have the fixes re-reviewed.

The review is done when no Blocking or Important findings remain. If no
subagent is available, say so in the PR.

## 7. Ready, PR, close

1. Run `git merge-tree --write-tree HEAD origin/main`. If main has moved,
   merge it and re-run the affected tests.
2. Commit and push any remaining implementation changes and any merge of
   main, then wait until the latest CI run that covers the last change CI
   does not ignore is green (`gh run list --branch manyhands/ticket/<id>`).
   A ticket whose changes CI ignores entirely needs none.
3. Set the status to `review_ready`, then add the review-ready comment.
   Inspect the resulting branch/HEAD and publication state.
4. If no PR exists, create one:
   `gh pr create --base main --head manyhands/ticket/<id> --title "<ticket title>" --body-file <file>`.
   Stop: `review_ready PR #n`.
5. Once the owner approves, use `manyhands-tickets` to save the resolution and
   prepare close. Show the lifecycle preview and wait for approval before
   confirming. Close merges into main, publishes and removes the context; do
   not merge the PR separately. Verify the result and PR state from outside
   the removed worktree. Stop: `closed`.

## Factory mode

Only when your prompt says "Factory mode" and names your role: `implementer`,
`reviewer` or `closer`. **Only this section applies.** The numbered steps 1
to 7, "Never" and "Last line of every run" do not. Fetch nothing
from `origin`, push nothing, open no PR, call no `gh`, dispatch no reviewer
and end with no last line. AGENTS.md's "Factory workers" section is the one
place that says what else changes for you and which checks your role runs.
This section names those checks and does not repeat them.

- **Where you are:**
  - Your sandbox holds your own clone and data directory. It has no remote,
    no key and no `gh`. The internet is reachable.
  - Your working directory is the ticket's worktree,
    `<clone>/.manyhands/worktrees/<ticket ID>`. The clone is the part of that
    path before `/.manyhands/worktrees/`.
  - Pass the clone as `--repo` to every `manyhands-cli` command that takes it
    (`id new` does not). Quote paths: they may hold spaces.
  - The clone has `main` and the ticket's branch, and nothing else. The
    branch already holds the primary the dispatcher gave you.
- **Read** with `ticket show` and `comment list` (`manyhands-finding-work`,
  `manyhands-comments`), and `git log` and `git diff main...HEAD` in the
  worktree. A comment whose `created_by` is at `manyhands.invalid`
  (`<name> <noreply@manyhands.invalid>`) is the factory's or a worker's. Any
  other, or none, is a person's.
- **Write the ticket only with the CLI.** Never edit a file under
  `.manyhands/` by hand.
  - `ticket save` for the status, and for nothing else of the ticket. Its
    title and body are the person's. This is this project's rule: the guard
    does not protect them.
  - `comment add` for every note. Mint its `comment_id` with
    `manyhands-cli id new` just before: the guard accepts only IDs minted
    during the run. Leave `created_by` out.
- **Do the work as commits** on the ticket's branch, in the worktree, under
  the clone's own identity. Edit an existing document's body under `docs/` as
  a file. Never write Manyhands' front matter, make a managed document or run
  a `document` verb.
- **Never.** The guard refuses the whole run, or the run is lost:
  - push, fetch, pull or add a remote;
  - call `gh`;
  - run `item sync`, `repo sync`, `poll once` or `ticket close`: they answer
    `publication_off`;
  - make, delete or move a branch (every `document` verb makes one), or
    commit to `main`;
  - amend, rebase or reset a commit already on the branch;
  - change `queue`, `priority`, `assignee`, `worker`, `worker_since`,
    `closed_at`, `closed_by`, `id` or `slug`;
  - set a status your role may not;
  - change another ticket, an existing comment, `.manyhands/factory/` or
    anything else under `.manyhands/`;
  - change `.gitattributes`, `.gitmodules` or the CI files;
  - run `git gc` or `git maintenance`, add a configuration include, or leave
    a link or FIFO in `.git`;
  - `ticket create`. The guard would accept a new ticket's branch, so this is
    this project's rule: follow-up work goes in your last comment, and a
    person files it.
- **Statuses:** only your role's. The implementer sets `implementing`,
  `waiting` and `review_ready`. The reviewer sets `review_passed` and
  `changes_requested`. The closer sets `done` and
  `changes_requested`. `merge_approved` is a person's.
- **Before you stop, commit everything you changed.** Work that is not
  committed is lost: the next run starts from a new clone, the ticket's status
  and its comments. The reviewer and the closer change no file themselves (the
  CLI commits their status and comments).
- **Your result** is the ticket's status and its comments. Add at least one
  comment per run: this is this project's rule, which the dispatcher does not
  enforce. Its last comment says what you did, the evidence and what
  is next. The dispatcher reads those, not the last line of your output.
- **Sign** every comment with the last line your prompt gives:
  `— <role>, <agent>, <worker>`.
- **Checks:** Cargo runs through Devenv, and your role runs the checks that
  AGENTS.md's "Factory workers" section gives it.

**Implementer.**

1. `open` or `changes_requested`: set `implementing`, then add a start
   comment. It gives the plan as steps and, for each acceptance item, the
   test that will prove it. After `changes_requested` it says how each note
   is addressed.
2. `implementing`: resume after the last comment.
3. `waiting`, taken again: read the person's answer, set `implementing` and
   go on.
4. If the ticket needs a choice between behaviors, a contract change, a new
   mechanism or the owner's input, add a comment that asks, set `waiting` and
   stop. Do not guess past it.
5. Write the test first and commit as you go.
6. When the work is done, run your checks, add a comment with their commands
   and results, and set `review_ready`. Your checks are the local CI tier (the
   static gates across the whole tree and `cargo test --locked --test e2e`)
   and the area's own tests, by AGENTS.md's table and case filters. Never
   start a whole SSH target between steps, or every target to "make sure":
   in earlier runs a broad run used up half a run and finished nothing. You
   cannot see the branch's CI run: the dispatcher publishes the branch after
   `review_ready`, and the person who sets `merge_approved` checks that run
   first. Never end your turn while a
   command runs: in factory mode the run ends with the turn, and a background
   command that outlives the run is killed with nothing to show.
   - A command that fits under the harness's foreground limit (Claude Code's
     `BASH_MAX_TIMEOUT_MS`, 10 minutes unless the factory raises it) runs in
     the foreground with a timeout under that limit.
   - A command that may outlast the limit runs in the background with its
     output in a log file and its exit status written to a file when it ends,
     for example `(cmd > run.log 2>&1; echo $? > run.exit) &`. Keep both files
     outside the tree. Then wait in the foreground with repeated waits, each
     shorter than the limit, such as an until-loop on `run.exit` with a
     timeout under the limit. After each wait, read the log's tail and wait
     again until the status file exists. Do not end the turn between waits.
7. If the checks would outlast the run, commit, say so in a comment and stay
   `implementing`. The next run continues.

**Reviewer.** Change no file of the work.

1. Read the ticket, its comments, `git diff main...HEAD` and the
   implementer's evidence.
2. Check the change against the ticket's acceptance and AGENTS.md. Run your
   checks.
3. Add one comment: what you checked, which tests you ran and their results,
   and the findings by severity.
4. Set `review_passed` when nothing blocks, else `changes_requested`.

**Closer.** The ticket is `merge_approved`: a person approved the branch as
it stood.

1. If `git merge-base --is-ancestor main HEAD` fails, run
   `git merge --no-edit main`, with nothing else in the commit. On a
   conflict, run `git merge --abort`, add a comment and set
   `changes_requested`.
2. `git merge-tree --write-tree HEAD main` must be clean, and your checks
   must pass.
   - **Outside-the-factory run.** If `git diff --name-only main...HEAD` lists
     a path under `src/factory/` or `src/bin/manyhands-cli/` that holds the
     CLI's factory, agent or queue verbs, AGENTS.md ("Factory workers")
     requires those tests to have run outside the factory before approval.
     Find a comment by a person (`created_by` not at `manyhands.invalid`)
     that records that run as passed, names the commit it ran on and gives
     the result (tests run, tests skipped). The run counts only if the
     branch still has that commit's code: `git diff <commit> HEAD --
     src tests Cargo.toml Cargo.lock` is empty, or touches nothing the run
     exercised. A merge of main that brings in no change to those paths
     does not void it. If there is no such comment, or the code moved since,
     the approval came before the run was reported: add a comment that says
     which is missing, set `changes_requested` and stop. Do not wait for the
     run, and do not run it yourself: it cannot run in the sandbox.
3. Change nothing else. Any other change voids the approval.
4. On a pass, add a comment with the evidence and set `done`. The
   dispatcher closes the ticket. On a failure, add a comment and set
   `changes_requested`.

## Never

- rebase or force-push;
- push to or merge into main manually, or merge the PR (`ticket close` in
  normal mode is the explicitly approved lifecycle operation, not a manual merge);
- dispatch Build or Regression;
- close the ticket before approval;
- post PR comments;
- edit another ticket's worktree;
- remove the worktree or branches manually (normal-mode `ticket close` owns
  its approved cleanup).

## Last line of every run

`ticket <id>: <state>`, where the state is one of:

- `implementing, next: <step>`
- `waiting`
- `blocked by <id>`
- `review_ready PR #n`
- `closed`
