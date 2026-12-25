# Formats

## Normal registered-checkout mode

Use `manyhands-overview`, then `manyhands-tickets` for status changes and
closure and `manyhands-comments` for comments, following the shared
[Manyhands operations](../../implementing-a-cycle/references/manyhands-operations.md)
reference. Read a fresh observation before a ticket save. A status update
changes only `status`; preserve all other fields. These project values are
`open`, `implementing`, `waiting`, `review_ready`, and a final resolution
(`done`, `wontdo`, `duplicate` or `obsolete`). Status text alone never closes
a ticket.

After review approval, save the resolution, prepare close, show the preview
and wait for approval before confirming. The CLI writes `closed_at` and
`closed_by`, merges, publishes and removes the context. Do not hand-write those
fields in normal mode or merge the PR first.

For comments, put the heading/body described below in the CLI's JSON `body`.
Use a fresh comment ID and a distinct request ID, with `created_by` set to your
model's name and vendor `noreply@` address to identify agent comments. Keep
input files outside the repository. The CLI supplies canonical metadata and
publishes the item's branch. Do not create comment Markdown files yourself.

## Comment bodies

Each kind of comment opens with a `##` heading, named in bold below with its
contents:

- **Started:**
  - the base SHA, and that `origin/main` was merged;
  - the plan as numbered steps;
  - each acceptance item and the test that proves it.
- **Checkpoint: `<step>`:**
  - the steps done, with their commits;
  - the tests run, and their results;
  - the next step.
- **Question for the owner:**
  - two or three sentences of context;
  - numbered questions. Each gives the options with the recommended one
    first, and each option's consequence;
  - what is paused, and what is already committed;
  - how to answer: a reply comment with `parent_id` set to this comment's ID,
    or the chat.
- **Owner decision (chat, `<date>`):** the owner's words, quoted.
- **Review-ready:**
  - what changed;
  - each acceptance item and its test;
  - the commands run, and their results;
  - the green CI run on the branch, with its link (or that CI ignores every
    change);
  - what was not run: the regression suite, which runs nightly;
  - the review rounds, with their finding counts;
  - proposed follow-ups;
  - the `merge-tree` result.
- **Closed:** the date and where the owner gave approval. Record this before
  close removes the context.

## Reviewer brief

```text
You are an independent reviewer of a change to Manyhands, a Rust project. Do
NOT edit files. Do not run cargo; reading and grep are enough.

Worktree: <path>. Branch: manyhands/ticket/<id>.
Change: `git diff origin/main...HEAD`.
Ticket: .manyhands/tickets/<id>/ticket.md (expected behavior, acceptance).
Plan: .manyhands/comments/<id>/<start comment>.md.

Check:
1. Does the change do what the ticket's expected behavior and acceptance
   criteria say? Name any criterion with no test, and any test that cannot
   fail.
2. Correctness: edge cases, error paths, concurrency, Windows and macOS
   paths, data loss, secrets and privacy.
3. Scope: changes beyond the ticket; edits to unrelated tests; behavior that
   changed without the ticket saying so.
4. AGENTS.md: shared library code must not depend on GPUI or GPUI Kit;
   desktop code uses gpui-kit only; Cargo.lock is committed with dependency
   changes; each new integration test target is in AGENTS.md's area table.
5. Quality: does it read like the surrounding code (naming, comment density,
   idiom)? Look for dead code and duplication.

Report numbered findings, each Blocking, Important or Minor, with file:line,
the problem and a concrete fix. Separate what you confirmed from what you
suspect. End with what you checked and found sound. Be terse; no preamble.
```

For a re-review, give the commit range of the fixes and the earlier findings.
Ask whether each finding is resolved, not just reworded, and whether the
fixes broke anything.

## PR body

Write it to a scratch file and pass it with `--body-file`.

```markdown
## Problem
<what the ticket asks for, and why>

## Change
<the behavior now, and the main code changes>

## Scope
<what is deliberately out of scope>

## Verification
- The static gates across the whole tree, with the toolchain and no-GPUI
  checks: <result>
- `cargo test --locked --test e2e` and the area's own tests: <commands and
  results>
- CI: <the green run's link, or "CI ignores every change">
- Not run here: the regression suite, which runs nightly.

## Review
<rounds, finding counts, and what changed as a result>

## Proposed follow-ups
<or "None">

Ticket: `<id>` (`.manyhands/tickets/<id>/ticket.md`)

🤖 Generated with [Claude Code](https://claude.com/claude-code)
```
