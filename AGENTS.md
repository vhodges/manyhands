# Manyhands

## Structure

- This is one root Cargo package, not a workspace. It declares two binaries:
  `manyhands` is the desktop entry point in `src/main.rs` and requires the
  `desktop` feature; `manyhands-cli` is the headless entry point in
  `src/bin/manyhands-cli.rs`.
- Put domain logic shared by both front ends in `src/lib.rs`. It must not
  depend on GPUI or GPUI Kit; those dependencies belong only to the desktop
  binary and desktop-only modules.
- Published skills: `skills/` is the canonical set that releases ship;
  `.agents/skills/` (which `.claude/skills` links to) holds the installed copy
  that agents in this repository read, plus the project-only skills
  (`implementing-a-cycle`, `planning-a-cycle`, `review-cycle-docs`,
  `working-on-a-ticket`), which exist only there. Never edit a published
  skill's installed copy. Edit it under `skills/`, then refresh the installed
  copies and commit both:
  `devenv shell -- cargo run --locked --bin manyhands-cli -- skills install --target agents --scope project --confirm`
  (without `--confirm` it only shows what differs). A library unit test
  (`skills::tests::installed_skills_of_this_repository_match_the_published_set`)
  fails when they drift.
- Desktop code depends directly on `gpui-kit` only. It supplies the compatible GPUI API through `gpui_kit::*`; a separate direct `gpui` dependency is forbidden.
- Initialize GPUI Kit with `gpui_kit::init(cx)` inside `app.run` before using components, and make `Root` the first view created for each window.

## Development

- Run local and agent Rust commands through Devenv: `devenv shell -- cargo <command>`.
  Existing GitHub Actions native runners may run Cargo directly for builds and
  tests (user-approved exception, 2026-10-05).
- In the Devenv shell, `manyhands-cli` is the pinned build of this
  repository's flake (`devenv.yaml`'s `manyhands` input) that this project's
  factory account runs. Do not run it on this machine's own registry, which
  an older build may not read: use a build of current main there,
  `target/debug/manyhands-cli`, or
  `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.
- Before submitting Rust changes, run the static gates across the whole tree:
  ```sh
  devenv shell -- cargo check --all-features --locked
  devenv shell -- cargo fmt --check
  devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
  devenv shell -- sh scripts/check-toolchain.sh
  devenv shell -- sh scripts/check-cli-no-gpui.sh
  ```
  The fast tier's sandbox tests (Wave 07 Cycle 07) need Devenv's bubblewrap, passt and iproute2 and unprivileged user namespaces; under Devenv they fail rather than skip when the sandbox cannot start.
  They cannot start inside another bubblewrap sandbox, such as a factory worker's, even with `/dev/net/tun` (Wave 07 Cycle 08's decision 17): there run them with `MANYHANDS_REQUIRE_SANDBOX=0`, and they skip.
- Then run the local test gate (owner decision, 2026-11-02). The full suite
  takes over two hours, and about 1 h 36 min of that is the SSH-harness
  targets, so a change runs the fast tier always and the SSH tier only where
  it touches that code. The full `cargo test` suite and native CI run after
  merge. This is a stopgap until a coverage-selected subset (70-80% of the
  full suite's coverage in 20 minutes or less) replaces it.
  1. **Fast tier, every change.** Every target except the SSH-harness ones,
     with the slow `repository::local_sync` unit tests skipped:
     ```sh
     devenv shell -- cargo test --all-features --locked --lib --bins \
       --test canonical_foundation --test cli --test discovery_rebuild \
       --test drafts --test e2e --test journal_rejection --test key_material \
       --test key_storage --test local_authoring --test mutation_bridges \
       --test mutation_confirmation --test mutation_contract \
       --test mutation_relationships --test mutation_replay \
       --test read_boundary --test read_characterization --test read_comments \
       --test read_contract --test read_credentials --test read_items \
       --test read_relationships --test read_repository --test read_status \
       --test recovery_foundation_gate --test remote_reservation \
       --test repository_enablement --test session_credentials \
       --test shared_key_registry -- --skip repository::local_sync::
     ```
     Add a new integration test target to this list, or to the SSH tier
     below if it uses `tests/support/ssh_harness.rs`.
  2. **SSH tier, by changed path.** Run each target whose path the change
     touches, through Devenv as `cargo test --all-features --locked --test
     <target>`:

     | Changed path | Also run |
     | --- | --- |
     | `src/repository/transport/`, `src/repository/keys/`, `tests/support/ssh_*` | every SSH-harness target |
     | `src/repository/remote/` | `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `remote_polling`, `cli_remote` |
     | `src/repository/local_sync/` | `--lib repository::local_sync::`, `remote_synchronization`, `remote_merge_recovery` |
     | `src/repository/mutation/` | `mutation_remote` |
     | `src/repository/promotion/` | `document_promotion` |
     | `src/repository/closure/` | `ticket_closure` |
     | `src/repository/comment_publication*` | `comment_publication` |
     | CLI remote commands in `src/bin/manyhands-cli/` | `cli_remote` |
     | a target's own files under `tests/` | that target |

     When unsure whether a change reaches an SSH target, run it.
  3. **Desktop-only and drafts changes** (`src/desktop/`, `src/drafts/`,
     `src/main.rs`) need only the fast tier.

  A ticket worked with the `working-on-a-ticket` skill may narrow the fast
  tier further to the tests relevant to its change (owner decision,
  2026-10-24); the static gates still run across the whole tree.
- Smoke-test the CLI skeleton with `devenv shell -- cargo run --locked --bin manyhands-cli`; it opens no window.
- Smoke-test the desktop app with `devenv shell -- cargo run --locked --features desktop --bin manyhands`; it requires an active desktop display.

## Testing Strategy

Owner decision, 2026-11-06. The SSH-harness targets run every case in its own
child process, one case after another, so each SSH case costs seconds and every
new one makes the suite slower. Test time is a budget. These rules override any
skill or plan that asks for broader runs.

### When to run what

- **Between steps:** run `cargo check` (or `clippy`) and only the tests you
  just wrote or changed, selected by exact name:
  `--lib <module>::<test>`, or `--test <target> <name> -- --exact`. An SSH
  target accepts the same name filter and `--exact`, so run a single case,
  never the whole target, to check a step.
- **Never run a whole SSH target between steps.** The fast and SSH tiers in
  Development run **once, at review-ready**. Run them again only for a target
  whose code or tests changed after that run.
- **Don't rerun green tests on an unchanged tree** to "make sure". A rerun
  needs a changed tree, a failure, or a specific doubt you can name.
- **Stop at 15 minutes.** If any single test command between steps takes
  longer than about 15 minutes, stop, narrow the filter, and note the slow
  target in the ticket instead of waiting it out.
- Record in the ticket which tests ran at each checkpoint, so the next session
  doesn't repeat them.

### Where a new test goes

Use the cheapest layer that can catch the regression:

1. **Library unit test (default).** Test decision logic directly: what to
   prune, merge, retry, report or reject. Use a local `git2` repository on
   disk, a registry in a tempdir, and an injected clock (`*_at(now)`
   functions). `src/repository/remote/poll_tests.rs` shows the pattern. Put
   variations in one table-driven test, not in many separate cases.
2. **Non-SSH integration target.** For CLI and public-API contracts, use a
   local or `file://` remote, not SSH.
3. **SSH-harness case, by exception.** Use only for behavior that depends on
   the transport: authentication, host trust, wire-protocol framing, network
   interruption, and output privacy over SSH. A new feature gets at most one
   SSH case, an end-to-end check that the pieces connect. Its edge cases
   belong in unit tests. Write in the plan why the behavior needs SSH.

Also:

- **No real waits.** Don't `sleep` to let time pass, to age a lease, or to wait
  out a throttle. Inject the clock or the duration instead. Sleeps already in
  the suite are debt to remove when you touch the test.
- **Desktop: test behavior, not appearance.** Test model state, actions,
  enablement, navigation and what a service receives. Don't add tests for
  fonts, icons, styles, layout or that a view "renders". If an existing
  appearance test breaks because of a deliberate visual change, delete it.
- **Golden fixtures:** one per output format or contract, not one per
  scenario.
- **Prefer extending an existing integration target** (a module under
  `tests/<target>/`) to creating a new one. Each target is a separate binary
  that has to link.
- **Each new test must catch something existing tests don't.** Before adding
  one, check whether a test already pins the behavior, and extend that test
  instead.

## Native CI

- The Build workflow (`.github/workflows/build.yml`) runs only when dispatched
  by hand. Ask the product owner before dispatching it; approval for one run
  does not carry over to the next piece of work.
- Native CI runs **after merge, on main**, not as a gate before merge (owner
  decision, 2026-10-17: most native failures were harness-related, and the
  wait of two hours or more blocked the next Cycle). A Cycle is review-ready
  and mergeable on its local Devenv gates. A native failure found after merge
  is fixed as follow-on work in a separate session, not by holding the Cycle
  that was merged.
- Dispatch it with `gh workflow run build.yml --ref <branch>`. A full run
  covers four targets (Linux x86_64 and aarch64, Windows x86_64, macOS
  aarch64) and can take more than two hours; Windows is the slowest.
- When a platform fails:
  1. Narrow the workflow matrix to the failing platform only, in a commit of
     its own.
  2. Fix the failure.
  3. Run the affected tests locally through Devenv, only those, not the whole
     suite.
  4. Push and dispatch the workflow again.
  5. When the narrowed run is green, restore the matrix to all four targets in
     a commit of its own and run the full set once more, so that a fix for one
     platform does not break another.
- A new integration test target is not run on the native targets until it is
  added to the test list in the workflow.

## Dogfooding Workflow

- For every Cycle in a Wave, create one Manyhands ticket before creating its
  implementation plan. The ticket is the record for the complete Cycle
  lifecycle: planning, implementation, verification, review, and closure.
- After C3 is merged, create and update tickets with `manyhands-cli ticket create`
  and `ticket save` against the registered main checkout
  `/home/vhodges/work/src/manyhands`. Run from an up-to-date main with
  `devenv shell -- cargo run --locked --bin manyhands-cli -- …`; this ticket
  branch's implementation does not make C3 available on main before merge.
- Before `ticket save` of your own Cycle ticket, commit your owned edits to its
  `ticket.md`: the CLI save checkpoints into that ticket's active worktree.
- Add comments with `manyhands-cli comment add --repo
  /home/vhodges/work/src/manyhands --id <ID> --input <file> --non-interactive
  --json --request-id <ULID>`: it saves the comment, merges main into the ticket
  branch if main moved, and publishes the branch. With a passphrase-protected
  key, load the key into ssh-agent first (`ssh-add`, with `SSH_AUTH_SOCK` set in
  the environment the agent runs in): Manyhands then signs through the agent and
  a non-interactive run publishes. Without it the comment is saved and its
  publication stays pending until it is resumed at the owner's terminal. Close a ticket with `manyhands-cli ticket close
  --repo /home/vhodges/work/src/manyhands --id <ID>` from the registered main
  checkout, after review approval: it records `closed_at`/`closed_by`, merges the
  ticket's branch into main, publishes main, and removes the branch and worktree,
  so it replaces the separate merge and cleanup. With a passphrase-protected key it
  runs at the owner's terminal, or with the key loaded in ssh-agent, since
  otherwise a non-interactive run answers
  `unlock_required` (switched 2026-11-04 after the first real close,
  `01M6KD8E25BWXQKF4REYM1DZMC`; C5 decision 9). Saving status text `closed` is not
  lifecycle closure.
- Exception: `working-on-a-ticket` status edits and closure keep that skill's
  own procedure until it is revised.
- Perform all implementation work for a Cycle in the ticket's worktree and on
  its branch. Exception (owner decision, 2026-11-02, D4 only): D4's Lanes A,
  B and C may run in local lane worktrees branched from the ticket branch and
  merged back into it, never rebased, before review-ready.
- Add Manyhands comments to the ticket at implementation-plan checkpoints to
  record progress, decisions, blockers, verification results, and review-ready
  status.
- Close the ticket with `ticket close` only after the associated change receives
  code-review or PR approval; the close performs the merge.

## Working on a ticket

A ticket's branch and worktree already exist, created from some earlier point
on main, and other work may have landed since. Before starting any planning or
implementation, fetch the latest main and **merge** it into the ticket branch
from inside the ticket worktree (`git merge origin/main`). Ticket branches are
pushed, so never rebase them: a rebase rewrites published history. Never rebase
main onto the ticket branch either. Repeat the fetch and merge whenever main
moves during the Cycle, and check `git merge-tree --write-tree HEAD
origin/main` before calling the work review-ready.

## Factory workers

This project's factory runs agents on tickets in its queue
(`.manyhands/factory/`, the `manyhands-factory` skill). Each runs in a sandbox
with its own clone and data directory and no remote or key. When your prompt
says "Factory mode":

- Follow the working-on-a-ticket skill's factory mode. "Dogfooding Workflow"
  and "Working on a ticket" above do not apply: there is no registered main
  checkout, nothing is fetched or published, and the dispatcher closes the
  ticket. Pass your clone as `--repo`.
- Cargo still runs through Devenv: the factory gives workers the Nix daemon
  (`nix_daemon = true`). Run tests as
  `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test …`: no Manyhands
  sandbox that uses the network can start inside a worker's (sandboxes
  without network do nest), and the real-sandbox tests' shared start check
  needs one, so all of those tests (those that begin with `sandbox_or_skip`)
  skip there instead of failing. Name the skipped tests in your evidence. A
  ticket that changes `src/factory/` or the CLI's factory, agent and queue
  verbs (`src/bin/manyhands-cli/`) has those tests run outside the factory
  before its approval: say so in the review-ready comment.
- The checks of each role (owner decision, 2026-12-12): the implementer, at
  review_ready, runs the static gates across the whole tree, the tests
  relevant to its change and the SSH targets the Development table selects by
  path; the reviewer reads the diff and the implementer's evidence and reruns
  by exact name only what it doubts; the closer runs the static gates and
  `git merge-tree`, and the relevant tests again only if main brought code
  since the review. The full suite and native CI run after merge.
- Never dispatch native CI or push.

## Linux Toolchain

- Keep `devenv.nix`'s GPUI runtime library list and `env.LD_LIBRARY_PATH` in sync. GPUI dynamically loads Wayland; removing the loader path causes `NoWaylandLib` at startup even when the Nix packages are installed.
- Commit `Cargo.lock` after Cargo dependency changes and `devenv.lock` after Devenv input changes.
