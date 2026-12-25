# Verification and delivery

## Local evidence

Read current main's `AGENTS.md`. Run local/agent Rust commands through Devenv. Before
submitting Rust changes, require success from:

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
devenv shell -- sh scripts/check-toolchain.sh
devenv shell -- sh scripts/check-cli-no-gpui.sh
```

Then, at review-ready, add `devenv shell -- cargo test --locked --test e2e`
(with the gates above, AGENTS.md's local CI tier) and the area's own tests its
table names for the changed paths. Don't run a bare full `cargo test`; the
regression suite runs nightly on main.

Follow AGENTS.md's Testing Strategy. During each task, run only the tests you
changed, by exact name, and never a whole SSH target. Run the review-ready
tests once, on the final amended Rust tree. Don't repeat them for unchanged
code or for ticket-only bookkeeping.
Commit lockfiles when their dependencies change. Preserve the library/desktop
boundary and GPUI toolchain rules in `AGENTS.md`.

Smoke-test the CLI with
`devenv shell -- cargo run --locked --bin manyhands-cli`.
When an active display is available, run
`devenv shell -- cargo run --locked --features desktop --bin manyhands` and verify
actual launch. Inspect display availability rather than assuming a headless host.
Stop only processes started for the smoke test. Record unavailable checks as
not run, with the reason.

For platform-sensitive changes, cover native path representation, permissions,
file-handle semantics, and platform-dependent C ABI types as relevant. Compare
paths using their intended representation; avoid mixed-separator fixture strings.
Credential tests must use isolated homes and fixed-message assertions that never
print secret buffers. Preserve production checks when fixing test assumptions.

## Review and push

Obtain independent whole-branch review against the approved requirements.
Resolve findings and verify fixes; retain the evidence and any stated limits.

A Cycle is review-ready once its local gates pass,
`git merge-tree --write-tree HEAD origin/main` shows that it merges cleanly,
and the latest CI run that covers its last change CI does not ignore is green
(AGENTS.md, Development).

When push/PR is authorized:

- Inspect remote changes, then publish the reviewed branch.
- If the push is not a fast-forward, follow the publishing section of
  [the preflight](worktree-preflight.md). Do not infer force-push
  authorization.
- Write PR prose to a body file or pass it as a structured argument.
- Describe the problem, the resulting behavior, the scope and the
  verification, link the green CI run, and say that the regression suite runs
  nightly after merge.

## CI and Build

Every push of the branch that CI does not ignore runs the CI workflow (the
static gates and `e2e` on Linux x86_64; AGENTS.md, "CI"). Watch it with
`gh run view <id> --json status,conclusion,jobs`, and read a failure with
`gh run view <id> --log-failed`. A red run that looks flaky is rerun once
(`gh run rerun <id> --failed`). Inspect the actual results on the intended
commit. Record exact commit and run links. Never report pending jobs as
passed.

The Regression workflow runs every test target nightly on main. Build runs
only when dispatched:
`gh workflow run build.yml --ref <branch> --field suite=ci|regression --field platforms=all|<target>`.
Each dispatch of Build or Regression needs the owner's approval; approval for
one run does not carry over to the next. The workflows run Cargo directly;
local commands stay in Devenv. Add a new integration test target to AGENTS.md's
area table.

A red nightly run, or a Build failure, found after merge is follow-on work in
a separate session, filed as a ticket with the owner's go-ahead. Do not hold
or reopen the merged Cycle for it. In that session:

- Obtain the job logs. Tell compilation, library-test, integration-test and
  infrastructure failures apart. An early failure can hide later failing
  targets.
- Follow AGENTS.md's platform-failure steps:
  1. Dispatch Build for the failing platform only.
  2. Fix the demonstrated cause, and add or keep a covering regression test.
  3. Run only the affected tests locally, through Devenv.
  4. Dispatch Build for that platform again.
  5. Once that run is green, dispatch it once more with `platforms=all`.
- Preserve existing platform and artifact coverage. Do not disable failing
  tests to make CI green.

## Approved merge and closure

Code review alone does not authorize merging. Once delivery is authorized,
commit intended changes, add the requested approval/verification comment with
`manyhands-comments`, and refresh stale test counts. Then set the ticket's
status to its resolution
(`done`, or `wontdo`, `duplicate` or `obsolete`) with `ticket save`, and close it
with `ticket close`, following current `AGENTS.md`, `manyhands-tickets` and
[Manyhands operations](manyhands-operations.md).
The close is the merge: it merges the ticket branch into main, publishes main,
and removes the branch and worktree. Show its prepared preview and wait for
the owner's approval before confirming. If a PR is open for the branch,
check afterwards that GitHub shows it merged. Do not
bypass required checks. Preserve unrelated edits in the main checkout.

## Separately authorized local cleanup

Normal `ticket close` already removes its worktree and branch with the approved
lifecycle operation. The following is only for leftover contexts or separately
requested Git cleanup, not an extra step after every close.

Merge approval alone does not authorize manual worktree deletion. When cleanup
is requested, inspect tracked, untracked, and relevant ignored files in the exact ticket worktree.
Preserve user data; remove disposable agent/build artifacts only within that scope.
Fetch main and verify the ticket tip is its ancestor. From outside the worktree,
remove it with `git worktree remove`, then use `git branch -d` for the local branch.
If removal refuses because of unique work, inspect and resolve preservation before
retrying; do not default to `--force`. Verify both removals. Leave other cycle
worktrees, the remote branch, and unrelated main-checkout edits alone unless
separately authorized.
