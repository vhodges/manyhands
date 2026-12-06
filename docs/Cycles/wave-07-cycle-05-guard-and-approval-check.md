---
id: 01M967SK60272SECG4R0XMZ0Y1
title: 'Wave 07 Cycle 05: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05: The Guard And The Approval Check

Ticket: vh-j4qek (`01M91AM5Y32PZEESZFJ7P4NAG4`), branch `manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 05 design](../plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-design.md). Plan: [Cycle 05 implementation plan](../plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md).

Status: **draft**, revision 1. Nothing has been implemented or run.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 4.

## Purpose And Authority

This is the fifth Cycle of Wave 07. The factory's workers run agents that hold no key, and the dispatcher publishes their work and closes their tickets. Two checks make that safe, and this Cycle builds both, in the library: the guard, which judges a worker's run before anything from it is published, and the approval check, which decides, immediately before the dispatcher closes a ticket, whether a person's approval of it still holds. The RFC calls the guard the boundary: a fault in either check could publish or merge work nobody approved. Nothing calls them yet: the dispatcher is Cycle 06's.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycle 04 amends it: decisions 7, 8, 12, 13 and 17; sections "The guard", "The approval check", "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.2, approved 2026-12-04: `MH-DISPATCH-002` (what an agent's run may publish), `MH-DISPATCH-003`, `MH-DISPATCH-004`, `MH-WORKFLOW-001` (reserved statuses and fields), `MH-WORKFLOW-002` and `MH-TRUST-002`; its decision 1.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. Wave 07 Cycle 04's Cycle document (vh-r0fxr, `01M945PFB20KABZHQ30V1YM6B1`): the workflow (K-2) and agents (K-3) this Cycle reads. Wave 07 Cycle 01's Cycle document (vh-9h0d1): a field with a problem reads as absent, so rules on fields test the raw keys of the front-matter mapping.
6. The [canonical content schema](../RFC/canonical-content-and-comment-schema.md): ticket and comment files.

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04 |
| Ticket branch holds current main | Not yet. The branch is at `10a04096`, behind `origin/main` `ac23210e`. Task 0 merges main once Cycle 04 has landed (merged, not rebased; pushed) |
| Dependencies | vh-9h0d1 (Cycle 01), closed and merged at `831efe63`: `ticket_fields`, `FieldProblemCode`, `is_valid_identity` and the owned keys. vh-r0fxr (Cycle 04), not yet merged: its implementation is on its branch (`de4668f9` when this was drafted) and running its gates. This Cycle reads its `Workflow`, `AgentDefinition`, `parse_workflow` and `parse_agent`, so Task 0 does not start until Cycle 04 is closed and merged |
| Running beside it | Cycle 04's session, until its close. No shared files: this Cycle adds files under `src/factory/` and edits `src/factory/mod.rs`, `src/desktop/model/edit/fields.rs`, `Cargo.toml`, `Cargo.lock` and the RFC and PRD. Any cargo command is announced to that session while it runs |
| Dependents | vh-eqzn3 (Cycle 06, the dispatcher) calls both checks and implements their records interface over its store |
| Overlapping open tickets | none found that edit `src/factory/` beyond Cycle 04, or check an agent's commits |
| Deployments | none: nothing calls the checks before Cycle 06 |

## Scope

1. **The guard** (design Part B): the RFC's rules 1 to 7 over the dispatcher's clone, with every new commit's status and reserved fields checked as well (decision 1). A refusal names the rule, the path, commit or ref, and the reason.
2. **The repository checks** both checks rely on (design Part A): no grafts, shallow history, replace refs, alternates or commit-graph files, a refusal on any missing object, and exactly one merge base wherever one is needed.
3. **The approval check** (design Parts C and D): the RFC's steps 1 to 5, with "set the status" and "later" read by history (decision 3), step 4's merge done file by file (decision 2), and the store's records taken through an interface that Cycle 06 implements.
4. **The identity rule** (design Part A): an author at `manyhands.invalid` is never a person, as a library function; the desktop's private copy of the rule calls it.
5. **Path folding** (design Part A): case, Unicode normalisation (NFC) and trailing dots and spaces, with `icu_normalizer`, already built through `git2`'s `url`, as a direct dependency.
6. **Tests**: library unit tests over local `git2` repositories, one table per rule and the RFC's attack table (design Testing).
7. **A security-focused review** of the code by a separate reviewer on the most capable model, before the final review and review-ready (plan Task 7).
8. **Amendments** to the RFC and the PRD (design D-1 to D-3).

## Explicit Exclusions And Downstream Obligations

- **Calling the checks** is Cycle 06's (vh-eqzn3), with the exchange, the quarantine refs, flags, notices and the store. This Cycle's obligations on Cycle 06, carried to its planning:
  - Record in its store every commit it fetches from the remote as seen from the remote, at `factory setup`'s clone and after every fetch, before it runs either check; record every commit the factory publishes as published by the factory, with the status the run that published it began at; and implement `FactoryRecords` (K-12) over those records.
  - Give the guard the refs it gave the worker and the worker's refs, by their names in the worker's clone, without `HEAD` or symbolic refs; the run's start and end from its clock; and the item IDs its index knows.
  - Keep its clone free of grafts, shallow history, replace refs, alternates and commit-graph files: clone at full depth, open it with `Repository::open` (never from the environment), and never run `git gc` or `git maintenance` in it.
  - Publish nothing from a run the guard refuses; record a passed run's new commits before publishing them, as the RFC says.
  - Run the approval check after a poll, against the commit the close's preview names, and confirm the close only when it holds.
  - Use the order in which it first saw commits for its wake-up conditions only: the approval check does not read the order (decision 3).
- **The store, the exchange and the worker's sandbox** are Cycles 06 and 07's.
- **No command-line surface**: no verb, result code, output shape or skill changes in this Cycle.

## Departures From The RFC And The Ticket

- **Every new commit's status and reserved fields** (decision 1). The RFC judges a run by its net effect (decision 7); PRD `MH-DISPATCH-003` refuses a run when "any of its commits" sets a status the agent may not set or changes a reserved field. The guard does both: paths are judged on the net result, and every new commit's ticket status and reserved fields are checked as well. The PRD's third clause, "changes something outside what the agent may publish", is judged on the net result, as the RFC says (design D-3).
- **An "ours" merge is the agent's change.** The RFC's rule 3 looks only at paths where T differs from S, but its Testing section names an "ours" merge as an attack. An "ours" merge leaves T equal to S while taking in the primary's history, so its close would undo what the primary changed since, under `.manyhands/` included. The guard counts as the agent's change every path where T differs from the file-by-file merge of S and B over M, which is the RFC's rule plus the primary changes the agent's merge dropped (K-5; settled from the RFC's attack list).
- **Step 4 merges file by file** (decision 2). The RFC says libgit2's merge "with no conflicts and no attribute merge drivers"; `git2` cannot turn the drivers off, so the check merges each path itself and uses libgit2's file merge, which reads no attributes, only where both sides changed a file.
- **"Set" and "later" by history** (decision 3). A commit sets a status when no parent has that value, and any person's status change that is not an ancestor of the approval revokes it. The ticket listed the first-seen order as an input; the check uses only whether a commit was seen from the remote, not the order.
- **More refusals than the RFC lists** (decision 4): commit-graph files, several merge bases, tree entries named `.git` in any case, `.gitattributes` and `.gitmodules` at any depth and in any case, and executable ticket and comment files.
- **The ticket's comment folder** is `.manyhands/comments/<ticket ID>/`, where the canonical schema keeps an item's comments; the RFC says only "the ticket's comment folder".

## Required Contract

K-1. **The repository checks.** Both checks refuse, before reading any history, when the clone has `info/grafts`, a non-empty `shallow` file, any ref under `refs/replace/`, `objects/info/alternates`, or `objects/info/commit-graph` or `objects/info/commit-graphs/` in its common directory. Any object either check needs that is missing refuses. Where a check needs a merge base, two commits with none, or with more than one, refuse.

K-2. **The guard's inputs.** The dispatcher's clone and: the ticket's ID; the publication remote's name and the primary branch's name, from which the guard reads P (`refs/remotes/<remote>/<primary>`) and the published refs (every ref under `refs/remotes/<remote>/`) itself; the refs the worker was given and the refs it returned, each a map from full ref name to commit; the worker's identity; the run's start and end; the governing workflow and the agent's definition; and the item IDs the caller's index knows. S is the given `refs/heads/manyhands/ticket/<ID>`, T the returned one. The guard writes nothing to the clone.

K-3. **Rule 1, new commits.** The new commits are those reachable from the returned refs and from no published ref. Each has the worker's name and address as author and as committer, at most two parents, each parent a new commit or one reachable from the ticket's published branch or from P, and author and committer times within the run, to the second. Every tree and blob a new commit reaches exists (a submodule entry names a commit that need not). Every new commit reachable from T holds the ticket's `ticket.md` with a front matter that parses, a `status` that is S's or one the agent's `may_set` names and the workflow does not reserve, and the same raw values as S for `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and the workflow's reserved fields (decision 1).

K-4. **Rule 2, refs.** The returned refs must include the ticket's branch. A returned ref named `refs/heads/manyhands/ticket/<ID>` that was not given, with a valid ID, is a new ticket (K-9). Every other returned ref must have been given, at the same commit; a given ref the worker did not return is allowed.

K-5. **Rule 3, the agent's changes.** B is the merge base of T and P, M the merge base of S and B. For each path, E is the merge of S's and B's versions over M's: B's when S's equals M's, S's when B's equals M's or S's, and a conflict otherwise. A path is the agent's change when T's version differs from E, or E is a conflict. A version is a path's blob or entry and its mode, or its absence.

K-6. **Rule 4, under `.manyhands/`.** The agent's changes under `.manyhands/` may only be: (a) the ticket's `.manyhands/tickets/<ID>/ticket.md`, present in T as a regular file (mode `100644`) that parses as a conforming ticket with no factory-field problem, whose raw front matter keeps `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and the workflow's reserved fields as S has them, and whose `status` is S's or one the agent's `may_set` names and the workflow does not reserve; other keys, the title and the body may change; (b) new files in `.manyhands/comments/<ID>/`, absent from S, each a regular file that parses as a conforming comment of the ticket, whose parent, when it names one, is a comment of the ticket at T, with `created_by` exactly the worker's identity and `created_at` within the run. Anything else under `.manyhands/` refuses: the configuration, the definitions, other tickets and their comments, and a change to or removal of an existing comment.

K-7. **Rule 5, elsewhere.** The agent's other changes are the work under review and are allowed, except a path whose last part folds (K-8) to `.gitattributes` or `.gitmodules`, at any depth.

K-8. **Rule 6, paths.** A path's fold is each part normalised to NFC, lowercased, normalised again and stripped of trailing dots and spaces. Among T's paths and the folders that hold them: two that differ but fold alike refuse; a first part that folds to `.manyhands` but is not exactly `.manyhands` refuses; any part that folds to `.git` refuses; a path that is not valid UTF-8 refuses. The same holds for each new ticket's tip.

K-9. **Rule 7, new tickets.** A new ticket's ID must not be one the caller's index knows, a branch `manyhands/ticket/<ID>` or `manyhands/document/<ID>` of the clone, a published ref of either kind, or a folder `.manyhands/tickets/<ID>/` or `.manyhands/comments/<ID>/` at P. Every new commit reachable from its tip has parents that are new commits or reachable from P. From the merge base of its tip and P, its changes are only its own `ticket.md`, added, and new comment files in its own comment folder: the `ticket.md` regular, conforming, with no factory-field problem, no `queue`, `assignee`, `worker`, `worker_since`, `closed_at` or `closed_by` key, and a `status` the workflow does not reserve; each comment as in K-6 (b). Every new commit reachable from its tip that holds its `ticket.md` has a front matter that parses, with no such key and no reserved status (decision 1).

K-10. **The guard's answer.** A pass gives the new commits, the new tickets' IDs and T's status. A refusal refuses the whole run and gives the rule (the repository checks, or rule 1 to 7), the subject (the repository, a ref, a commit or a path) and a reason from a fixed list (design Part B). The checks run in a fixed order and the first refusal is the answer: the repository checks, rule 2, rule 1, rule 3, rule 6, rule 4, rule 5, rule 7. Any error reading the clone refuses.

K-11. **The identity rule.** An address whose part after the last `@` is `manyhands.invalid`, in any ASCII case, is the factory's, and its author is never a person. Workers commit as `<worker> <noreply@manyhands.invalid>` and the dispatcher as `Manyhands Factory <noreply@manyhands.invalid>` (RFC decision 12).

K-12. **The approval check's inputs.** The dispatcher's clone, the ticket's ID, T (the commit the close's preview names), P (the published primary's tip), the governing workflow, and the store's records as an interface: whether a commit was seen from the remote, whether the factory published it, and the status the run that published it began at. A commit's status is the `status` string of the ticket's `ticket.md` at that commit, or none. A person's change is a commit, reachable from T, that the factory did not publish and whose author's address is not the factory's (K-11). The check writes nothing to the clone.

K-13. **Steps 1 and 2** (decision 3). A commit sets a status when its status is that value and no parent's is. The approval candidates are the person's changes seen from the remote that set the approval status. None voids the approval; two of which neither is an ancestor of the other void it; otherwise A is the one every other candidate is an ancestor of. Any person's change, seen from the remote or not, that is not A, is not an ancestor of A, and whose status differs from every parent's and is not the approval status, revokes the approval.

K-14. **Step 3.** Following T's parents while they carry the close status reaches the commits that set it. Each must have been published by a run that began at the approval status, as the records say, and must have A as an ancestor.

K-15. **Step 4** (decision 2). B is the merge base of T and P. X is A's tree when A is B or has B as an ancestor; otherwise the file-by-file merge of A's and B's trees over their merge base: for each path, the side that differs from the base, either side when they agree, and libgit2's file merge when both sides changed a regular file and the modes resolve (equal, or one side keeps the base's, which takes the other's); anything else, or a file merge that is not clean, voids the approval with the path. With `.manyhands/comments/<ID>/` left out, and the ticket's `ticket.md` compared without `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since` (its other keys and its body compared as values, or its bytes when either side does not parse), T's tree must equal X's; the first path that differs voids the approval. No attribute file, merge driver or rename detection takes part.

K-16. **Step 5 and the answer.** T's status must be the one the workflow attaches `close` to; a workflow with no `close` voids the approval. The steps run in the order 1, 2, 5, 3, 4. The answer is the approval's commit and its author when it holds, or the step, the reason and the commit or path when it is void.

## Acceptance And Exit Evidence

| ID | Requirement | Proof (planned; nothing run yet) |
| --- | --- | --- |
| A1 | K-1 | Library table: a clean clone passes; each of grafts, a shallow file, a replace ref, alternates, a commit-graph file and a commit-graphs folder refuses; a missing tree, a missing blob; no merge base and a criss-cross with two (Tasks 1 to 3) |
| A2 | K-8 | Library table of folds and collisions: case, NFC against NFD, a trailing dot and a trailing space, `.Manyhands`, `.git` and `.GIT.`, a folder against a file, a path that is not UTF-8, and distinct paths passing (Task 3) |
| A3 | K-11 | Library table of addresses, and the desktop's existing suggestion tests unchanged and green (Task 1) |
| A4 | K-2 to K-4, K-10 | Library table, one row per check of rules 1 and 2, decision 1's rows included (a reserved status set and then undone, a reserved field changed and restored), and a clean run's answer (Tasks 1 and 2) |
| A5 | K-5 to K-8 | Library tables of rules 3 to 6: a primary change taken in passes, a dropped one under `.manyhands/` refuses, each allowed and refused change under `.manyhands/`, and each path rule (Task 3) |
| A6 | K-9; the RFC's attack table | Library table of rule 7, and the attack table: an "ours" merge, a merge of an old commit restoring a reserved status, a deleted comment, a forged comment author, a hand-built merge tree, an octopus merge, a parent from another ticket's branch, a case-folded path, a non-regular `ticket.md`, a planted ticket on the assigned branch; a document edited on the ticket's branch passes (RFC decision 17); `.gitattributes` and `.gitmodules` refuse (Task 4) |
| A7 | K-12 to K-14, K-16 | Library table of the approval check's steps 1, 2, 3 and 5: an approval that holds, none, two concurrent, a worker's or the factory's or an unseen commit not counting, a person's revocation after the approval and one on a parallel line merged later (decision 3), a close status set by a run that began elsewhere or before the approval, a status that is not the close status (Task 5) |
| A8 | K-15 | Library tables of the file-by-file merge and of step 4: field, comment and clean primary-merge changes keep the approval; a title, body or other file change, a conflict, a rename on one side with an edit on the other, and a both-sides change with `merge=union` in the clone's attributes each void it (Task 6) |
| A9 | Scope item 7 | The security-focused review's findings and their resolution in the ledger (Task 7) |
| A10 | Scope item 8 | The RFC and PRD amendments (Task 7) |
| A11 | AGENTS.md gates | Static gates and the fast tier once at review-ready; no SSH target, since no path in AGENTS.md's table changes (Task 8) |

## Product-Owner Decisions

Decisions 1 to 4 of 2026-12-06, answering the planning questions:

1. **Net effect, plus every commit's status and reserved fields** (2026-12-06). The guard judges paths on the run's net result, as RFC decision 7 says, and also checks the ticket's status and reserved fields on every new commit, so PRD `MH-DISPATCH-003`'s "any of its commits" holds for them. A run that sets a reserved status in one commit and undoes it in a later one is refused. Chosen over the net effect only, which would have needed the PRD amended.
2. **Step 4 merges file by file** (2026-12-06). The approval check merges each path three ways itself and uses libgit2's file merge, which reads no attributes, where both sides changed a file; a conflict, a binary file or a mode clash voids the approval, and there is no rename detection, so a file renamed on one side and edited on the other voids it and a person approves again. Chosen over libgit2's tree merge with its attributes shut out, which the operator's global Git setup could break for every close.
3. **"Set" and "later" by history** (2026-12-06). A commit sets a status only when no parent already has that value, and any person's status change that is not an ancestor of the approval revokes it, including one made on a parallel line before the approval and merged later. A false revocation costs a re-approval. Chosen over the order in which the dispatcher first saw the changes.
4. **The outline and its rules** (2026-12-06). The owner had the documents written from the outline presented in chat, with the twelve rules it listed, each of which can only refuse a legitimate run (design R-1 to R-12).

## Known Limits

- A run that passes through a reserved status, or changes a reserved field and restores it, is refused, though it leaves nothing behind (decision 1).
- An agent's merge of the ticket's published branch, when a person published to it during the run, counts that person's changes as the agent's: under `.manyhands/` and in the reserved fields they refuse the run. The dispatcher merges such changes itself after the guard.
- A file renamed on one side and edited on the other, merged after the approval, voids it (decision 2), as do both sides changing one file where git's attributes would have merged it.
- A person's status change on a parallel line, merged after the approval, revokes it even when it was made first (decision 3). A status change committed by hand in the dispatcher's clone revokes it too.
- Commit times are a sanity bound only: a worker can choose any time within the run.
- Folding covers case, NFC and trailing dots and spaces, not every file system's rules (an NTFS short name such as `GIT~1`, for one).
- A repository whose primary holds two paths that fold alike, or a path that is not UTF-8, has every run refused until a person fixes the primary.
- A commit-graph file in the clone, written by `git gc` or `git maintenance`, refuses every run and every approval until it is removed.
- An approval made by a commit not yet seen from the remote does not count, so a person's approval reaches the factory only once the dispatcher has fetched it.

## Open Questions

None. The owner answered four on 2026-12-06 (decisions 1 to 4).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The PRD refuses a run for "any of its commits"; the RFC judges the net effect | decision | Decision 1 | PRD `MH-DISPATCH-003`; RFC decision 7 |
| Planning research | `git2` cannot turn off attribute merge drivers | decision | Decision 2 | Design F-9, F-10 |
| Planning research | "Set the status" for a merge, and "later" in step 2 | decision | Decision 3 | RFC "The approval check" |
| Planning research | The RFC's rule 3 does not refuse an "ours" merge, which its attack list names | settled | K-5; design R-13; D-1 | RFC rule 3 and "Testing" |
| Planning research | libgit2 trusts a commit-graph file without reading the commits | ruling | K-1; design R-1 | Design F-11 |
| Planning research | libgit2's merge base picks one of several by commit time | ruling | K-1; design R-2 | Design F-12 |
| Planning research | NFC needs a crate | ruling | `icu_normalizer` as a direct dependency; design R-6 | Design F-14 |
| Planning research | The store is Cycle 06's | ruling | `FactoryRecords` (K-12); obligations on Cycle 06 | Cycle 04 Explicit Exclusions |
| Planning research | The RFC's example blocks are read by Cycle 04's tests | ruling | The amendments leave them alone (design D-1) | Design F-16 |
