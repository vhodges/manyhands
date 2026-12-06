---
id: 01M967SK60272SECG4R0XMZ0Y1
title: 'Wave 07 Cycle 05: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05: The Guard And The Approval Check

Ticket: vh-j4qek (`01M91AM5Y32PZEESZFJ7P4NAG4`), branch `manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`. Wave: [Wave 07](../Waves/wave-07-implementation-queues.md). Design: [Cycle 05 design](../plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-design.md). Plan: [Cycle 05 implementation plan](../plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md).

Status: **draft**, revision 3. Revision 3 has not been independently reviewed. Nothing has been implemented or run.

Revision history:

- Revision 1 (Cycle document `fbaf531d`, design `6df134fb`, plan `7ebee01e`): first draft, after the owner's decisions 1 to 4.
- Revision 2: three independent reviews of revision 1 (source and feasibility: 2 Blocking, 7 Important, 8 Minor; contract, consistency and completeness: 0 Blocking, 9 Important, 10 Minor, 5 owner questions; adversarial: 1 Blocking, 7 Important, 8 Minor, 6 false refusals), each finding checked against the source or its authority before it was applied, and the owner's decisions 5 to 7.
- Revision 2 (Cycle document `acfd08f9`, design `237826e2`, plan `7649797c`).
- Revision 3: a scoped re-review of revision 2 (0 Blocking, 10 Important, 9 Minor) and an adversarial round (0 Blocking, 6 Important, 12 Minor), each finding checked against the source before it was applied. The bounds drew findings in both rounds, so revision 3 states them as required outcomes (K-3) and makes plan Task 3 test-first with a design checkpoint. Not independently reviewed.

## Purpose And Authority

This is the fifth Cycle of Wave 07. The factory's workers run agents that hold no key, and the dispatcher publishes their work and closes their tickets. Two checks make that safe, and this Cycle builds both, in the library: the guard, which judges a worker's run before anything from it is published, and the approval check, which decides, immediately before the dispatcher closes a ticket, whether a person's approval of it still holds. The RFC calls the guard the boundary: a fault in either check could publish or merge work nobody approved. Nothing calls them yet: the dispatcher is Cycle 06's.

Authorities, in order:

1. The [Implementation Queues RFC](../RFC/implementation-queues.md), approved 2026-12-04 and merged as `032c2ffc`, as Cycle 04 amends it: decisions 7, 8, 12, 13 and 17; sections "The dispatcher", "The guard", "The approval check", "Testing" and "Risks".
2. The [Implementation Queues PRD](../PRD/implementation-queues.md), 0.2, approved 2026-12-04: `MH-DISPATCH-002` (what an agent's run may publish), `MH-DISPATCH-003`, `MH-DISPATCH-004`, `MH-WORKFLOW-001` (reserved statuses and fields), `MH-WORKFLOW-002` and `MH-TRUST-002`; its decision 1. The ticket also cites `MH-TRUST-001` (no credential in a sandbox), which is Cycle 07's to meet; this Cycle relies on it.
3. This Cycle's Product-Owner Decisions, below.
4. AGENTS.md, including its Testing Strategy and local test gate.
5. Wave 07 Cycle 04's Cycle document (vh-r0fxr, `01M945PFB20KABZHQ30V1YM6B1`): the workflow (K-2) and agents (K-3) this Cycle reads. Wave 07 Cycle 01's Cycle document (vh-9h0d1): a field with a problem reads as absent, so rules on fields test the raw keys of the front-matter mapping.
6. The [canonical content schema](../RFC/canonical-content-and-comment-schema.md): ticket, comment and document files, and one ID per item.

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `032c2ffc`, 2026-12-04 |
| Ticket branch holds current main | Not yet. The branch is at `10a04096`, behind `origin/main` `b56e4bc6`. Task 0 merges main (merged, not rebased; pushed) |
| Dependencies | vh-9h0d1 (Cycle 01), closed and merged at `831efe63`: `ticket_fields`, `FieldProblemCode`, `is_valid_identity` and the owned keys. vh-r0fxr (Cycle 04), closed and merged at `f0ad4531` on 2026-12-06, its documents promoted: this Cycle reads its `Workflow`, `AgentDefinition`, `parse_workflow` and `parse_agent`. vh-j4qek is ready |
| Shared files | Cycle 04 edited `src/factory/mod.rs`, `Cargo.toml`, `Cargo.lock` and the RFC and PRD before it merged; this Cycle's work starts from a branch that holds them. The PRD is at 0.3 |
| Dependents | vh-eqzn3 (Cycle 06, the dispatcher) calls both checks, implements their records interface over its store, and takes on the obligations below |
| Overlapping open tickets | none found that edit `src/factory/` beyond Cycle 04, or check an agent's commits |
| Deployments | none: nothing calls the checks before Cycle 06 |

## Scope

1. **The guard** (design Part B): the RFC's rules 1 to 7 over the dispatcher's clone, with rule 3 judged against a file-by-file merge of S and the primary (decision 5), and every ticket file in every new commit checked as well (decisions 1 and 7). A refusal names the rule, the path, commit, ref or object, and the reason.
2. **The repository and object checks** both checks rely on (design Part A): no grafts, shallow history, replace refs, alternates or commit-graph files; a refusal on any missing object, object of the wrong type or malformed tree; exactly one merge base wherever one is needed; and bounds on what one check reads, stated as required outcomes (decision 7, K-3).
3. **The approval check** (design Parts C and D): the RFC's steps 1 to 5, with "set the status" and "later" read by history (decision 3), step 4's merge done file by file (decision 2), the close's own merge checked as well (decision 6), and the store's records taken through an interface that Cycle 06 implements.
4. **The identity rule** (design Part A): an author at `manyhands.invalid` is never a person, as a library function; the desktop's private copy of the rule calls it.
5. **Path folding** (design Part A): case, Unicode normalisation (NFC) and trailing dots and spaces, and for the names Git and Manyhands treat specially, the further aliases of macOS and Windows file systems, with `icu_normalizer`, already built through `git2`'s `url`, as a direct dependency.
6. **Tests**: library unit tests over local `git2` repositories, one table per rule and the RFC's attack table (design Testing).
7. **A security-focused review** of the code by a separate reviewer on the most capable model, before the final review and review-ready (plan Task 9).
8. **Amendments** to the RFC and the PRD (design D-1 to D-3).

## Explicit Exclusions And Downstream Obligations

- **Calling the checks** is Cycle 06's (vh-eqzn3), with the exchange, the quarantine refs, flags, notices and the store. This Cycle's obligations on Cycle 06, carried to its planning:
  1. **Records.** Record in its store, as seen from the remote, every commit newly reachable from its remote-tracking refs, at `factory setup`'s clone and after every fetch, before it runs either check. Record as published by the factory exactly a passed run's `new_commits` and its own commits at the factory's address, never a commit whose author is a person. Record, for each of a run's new commits reachable from the assigned ticket's tip, the pass's `began` as the status the run began at, write-once: a commit given two different start statuses answers none. Implement `FactoryRecords` (K-17) over those records.
  2. **The guard's inputs.** Give the guard the refs it gave the worker, and the worker's refs exactly as the worker listed them, duplicates included, without filtering; the run's start and end from its clock; the item IDs its index knows, refreshed after its last poll, with the IDs of every pass it has persisted and not yet published; and the worker's identity as `FactoryIdentity::worker(<worker>)`, which is also the identity the worker's clone commits and comments with.
  3. **Before the run.** Publish the worker record first, so that S is published (K-7 refuses otherwise).
  4. **The clone.** Keep its clone free of grafts, shallow history, replace refs, alternates and commit-graph files: clone at full depth, open it with `Repository::open` (never from the environment), and never run `git gc` or `git maintenance` in it. Put quarantine refs neither under `refs/remotes/` nor under `refs/heads/manyhands/ticket/` or `refs/heads/manyhands/document/`.
  5. **One at a time.** Hold the repository's lock from the guard through recording, adoption and publication, so that no poll moves the published refs during a check and two runs cannot both pass the same new ticket ID.
  6. **Publishing.** Publish nothing from a run the guard refuses. Publish exactly the refs a pass names (`GuardPass.refs`) and the commits they reach, after recording its new commits. Persist a pass before adopting any new ticket's branch, and after a restart publish from the persisted pass rather than running the guard again (a new ticket's adopted branch would make it refuse, K-11).
  7. **The close.** Poll, then, holding the repository's lock from the approval check through the close, run the check against the commit the close's preview names and the published primary the close will merge with; confirm the close only when it holds; if the close's synchronization moves the ticket's context or the primary away from the checked T or P, abandon or re-check before it merges.
  8. **Order.** Use the order in which it first saw commits for its wake-up conditions only: the approval check does not read it (decision 3).
- **The store, the exchange and the worker's sandbox** are Cycles 06 and 07's.
- **No command-line surface**: no verb, result code, output shape or skill changes in this Cycle.

## Departures From The RFC And The Ticket

- **Every ticket file in every new commit** (decisions 1 and 7). The RFC judges a run by its net effect (decision 7); PRD `MH-DISPATCH-003` refuses a run when "any of its commits" sets a status the agent may not set or changes a reserved field. The guard does both: paths are judged on the net result, and every ticket file in every new commit is checked as well. The PRD's third clause, "changes something outside what the agent may publish", is judged on the net result, as the RFC says (design D-3).
- **An "ours" merge is the agent's change** (decision 5). The RFC's rule 3 looks only at paths where T differs from S, though its Testing section names an "ours" merge as an attack. The guard counts as the agent's change every path where T differs from the file-by-file merge of S and B over M (K-6).
- **Step 4 merges file by file** (decision 2), and **the close's merge is checked too** (decision 6). The RFC says libgit2's merge "with no conflicts and no attribute merge drivers"; `git2` cannot turn the drivers off, so the check merges each path itself and uses libgit2's file merge, which reads no attributes, only where both sides changed a file. It also voids the approval when T and the primary the close will merge with conflict file by file.
- **"Set" and "later" by history** (decision 3). A commit sets a status when no parent has that value; any person's status change that is not an ancestor of the approval revokes it. A person's change counts for a revocation whether or not the dispatcher saw it come from the remote, a departure from RFC decision 13's definition, which an approval still meets in full. The ticket listed the first-seen order as an input; the check reads only whether a commit was seen from the remote.
- **More refusals than the RFC lists** (decisions 4 and 7): commit-graph files; several merge bases; malformed trees, wrong object types and bad modes; bounds on size; tree entries that name `.git` under the HFS+ and NTFS aliases Git knows; `.gitattributes` and `.gitmodules` at any depth and under those aliases, in every new commit; root entries shaped like NTFS short names; a returned branch whose name is not valid, is repeated or names no commit; a T that does not descend from S or comes from elsewhere, or an S that is not published; executable ticket and comment files; a new ticket that sets a reserved field or has no `ticket.md` of its own; a new comment, ticket or managed document whose ID another item has, or whose ID's time is outside the run.
- **Refs outside `refs/heads/`** in the worker's list are ignored rather than refused: they are never published (K-7, obligation 6).
- **Inputs the guard reads itself.** The ticket lists S, T, P and the published refs as inputs; the guard reads P and the published refs from the clone once, at its start, rather than taking them from the caller.
- **The order of the checks** is fixed (K-15, K-20), and the approval check runs its steps in the order 1, 2, 5, 3, 4.
- **Step 3's setters** must also descend from the approval (K-18).
- **The ticket's comment folder** is `.manyhands/comments/<ticket ID>/`, where the canonical schema keeps an item's comments; the RFC says only "the ticket's comment folder". A comment's parent must be a comment of the ticket.

## Required Contract

K-1. **The repository checks.** Both checks refuse, before reading any history, when the clone has `info/grafts`, a non-empty `shallow` file, any ref under `refs/replace/`, `objects/info/alternates`, or `objects/info/commit-graph` or `objects/info/commit-graphs/`, each looked for in the Git directory and in the common directory.

K-2. **Objects and trees.** Every object either check reads must exist and have the type its use requires: a commit where a commit is named, a tree for a `040000` entry, a blob for a `100644`, `100755` or `120000` entry; a `160000` entry names a commit outside the clone and is not read. Its type and size are read from its header before its content. Every tree either check reads in full must be well formed: entry names not empty, not `.` or `..`, without `/` or `\`; no name twice, a file and a folder of one name included; entries in Git's order; raw modes only `040000`, `100644`, `100755`, `120000` and `160000`; and no entry whose special fold (K-9) is `.git`. Any failure refuses, naming the object.

K-3. **Bounds** (decision 7), counted per check, each beyond its bound refusing with `too_large`, and every walk iterative:

| Bound | Limit |
| --- | --- |
| A commit object, read from its header | 1 MiB |
| A tree object | 16 MiB |
| A ticket or comment file | 256 KiB |
| A changed `.md` file under `docs/` | 1 MiB |
| Bytes of ticket, comment and document files parsed | 64 MiB |
| New commits, counted while they are enumerated, before any other walk over them | 10,000 |
| New tickets | 100 |
| New comments | 1,000 |
| Distinct trees validated | 1,000,000 |
| Paths in one snapshot, and their bytes | 2,000,000 paths, 256 MiB |
| Tree depth, and a path's length | 128 levels, 4,096 bytes |

A lookup of one path validates the trees on that path only and counts toward none of the tree and path bounds. These are required outcomes: on any input, a check answers within them without exhausting memory or the stack; plan Task 3 is test-first and its mechanism is decided at a design checkpoint.

K-4. **Merge bases.** Where a check needs a merge base, both commits are read first; two commits with no merge base, or with more than one, refuse.

K-5. **The guard's inputs.** The dispatcher's clone and: the ticket's ID; the publication remote's name and the primary branch's name, from which the guard reads, once at its start, P (`refs/remotes/<remote>/<primary>`), the ticket's published branch (`refs/remotes/<remote>/manyhands/ticket/<ID>`, if any) and the published refs (every ref under `refs/remotes/<remote>/`); the refs the worker was given, a map from full ref name to commit; the refs the worker returned, a list of names and commits as the worker listed them; the worker's identity; the run's start and end; the governing workflow and the agent's definition; and the item IDs the caller knows. S is the given `refs/heads/manyhands/ticket/<ID>`, T the returned one. The published commits are every commit reachable from a published ref. The guard writes nothing to the clone.

K-6. **Rule 3, the agent's changes** (decision 5). B is the merge base of T and P, M the merge base of S and B. For each path, E is the merge of S's and B's versions over M's: B's when S's equals M's, S's when B's equals M's or S's, and a conflict otherwise; a path that is a file on one side of the merge and a folder on the other is a conflict. A path is the agent's change when T's version differs from E, or E is a conflict. A version is a path's object ID and raw mode, or its absence.

K-7. **Rule 2, refs.** A returned ref outside `refs/heads/` is ignored: it is not judged and never published. Each other returned name must be a valid ref name without NUL, listed once, naming a commit. The ticket's branch must be among them. S must be published (reachable from the ticket's published branch). T must be S, or descend from S and be a new commit or reachable from the ticket's published branch. A returned `refs/heads/manyhands/ticket/<ID>` that was not given, whose `<ID>` is a valid item ID, is a new ticket (K-11). Every other returned ref must have been given, at the same commit; a given ref the worker did not return is allowed.

K-8. **Rule 1, new commits.** The new commits are those reachable from a returned ref under `refs/heads/` and not published. Each has the worker's name and address as author and as committer, at most two parents, each parent a new commit or one reachable from the ticket's published branch or from P, and a committer time within the run, to the second. Every tree and blob a new commit reaches passes K-2 and K-3.

K-9. **Rule 6, paths.** A name's fold is the name normalised to NFC, lowercased character by character with final sigma taken as sigma, normalised again and stripped of trailing dots and spaces. A name's special fold is its fold after removing the code points Git ignores on HFS+ (U+200C to U+200F, U+202A to U+202E, U+206A to U+206F and U+FEFF) and dropping anything from its first `:`, with these NTFS short names taken as their long names: `git~1` as `.git`; `gitmod~1` to `gitmod~4` and `gi7eba~1` to `gi7eba~9` as `.gitmodules`; `gitatt~1` to `gitatt~4` and `gi7d29~1` to `gi7d29~9` as `.gitattributes`; `manyha~1` to `manyha~4` as `.manyhands`. In every tree of T, and of each new ticket's tip, in this order: a name that is not valid UTF-8 refuses; a root entry whose special fold is `.manyhands` but is not exactly `.manyhands`, or that has the form of a short name (one to six characters, `~`, a digit), refuses; two names in one tree that differ but fold alike refuse.

K-10. **Rule 4, under `.manyhands/`.** S's and T's `.manyhands/tickets/<ID>/ticket.md` must each be a regular file (mode `100644`) that parses as a conforming ticket. The agent's changes under `.manyhands/` may only be: (a) that `ticket.md`, with no factory-field problem, whose raw front matter keeps `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and the workflow's reserved fields as S has them (a null value equal to an absent key), and whose `status` is S's or one the agent's `may_set` names and the workflow does not reserve; other keys, the title and the body may change; (b) new files `.manyhands/comments/<ID>/<comment ID>.md`, absent from S, each a regular file that parses as a conforming comment of the ticket, whose parent, when it names one, is a comment of the ticket at T, with `created_by` exactly the worker's identity, `created_at` within the run, and a comment ID that is unknown (K-13) and whose time is within the run. Anything else under `.manyhands/` refuses: the configuration, the definitions, other tickets and their comments, and a change to or removal of an existing comment.

K-11. **Rule 7, new tickets.** A new ticket's ID must be unknown (K-13), not a branch `manyhands/ticket/<ID>` or `manyhands/document/<ID>` of the clone or a published ref of either kind, and its time must be within the run. Every parent of a new commit reachable from its tip is a new commit or reachable from P. From the merge base of its tip and P, its changes are its own `ticket.md`, absent at the base and present at the tip, and new comment files in its own comment folder: the `ticket.md` regular, conforming, with no factory-field problem, no non-null key the workflow reserves (`is_reserved_field`), no `closed_at` or `closed_by`, and a `status` the workflow does not reserve; each comment as in K-10 (b).

K-12. **Rule 5, elsewhere.** The agent's other changes are the work under review and are allowed, except: a path with a part whose special fold is `.gitattributes` or `.gitmodules`, at any depth; and a changed `.md` file under `docs/` whose front matter names it a managed item (`manyhands_managed: true`) with an `id` that another changed managed document of T also has, or that is known (K-13) and is not the `id` S has at the same path or at a path T no longer has.

K-13. **Known IDs.** An ID is known when the caller knows it (its index, and the IDs of any pass not yet published), a branch or published ref of the clone names it, a ticket folder, comment folder or comment file at P or S names it, it is the assigned ticket's, or another new ticket or new comment of the same run uses it.

K-14. **Every new commit** (decisions 1 and 7). For each new commit and each `.manyhands/tickets/<X>/ticket.md` it holds: when `X` is the assigned ticket, the file is readable, with a status that is S's or allowed (K-10 (a)) and the protected keys as S has them; when `X` is a new ticket of the run, its front matter parses, with no non-null reserved field, no closure key and no reserved status; otherwise the file's version is one of the commit's parents' versions at that path, absent included. Every path whose special fold is `.gitattributes` or `.gitmodules` likewise has a version one of the commit's parents has. A new commit without the assigned ticket's `ticket.md` is allowed.

K-15. **The guard's answer.** The checks run in a fixed order (design Part B), and the first refusal is the answer: K-1; rule 2's names and S (K-7); the new commits enumerated and counted; rule 2's T; rule 1 (K-8, with K-2 and K-3 for new commits); rule 3 (K-4, K-6); rule 6 (K-9); rule 4 (K-10); rule 5 (K-12); rule 7 (K-11); and K-14, reported under rule 1. A refusal refuses the whole run and gives the rule (the repository checks, or rule 1 to 7), the subject (the repository, a ref, a commit, an object or a path) and a reason from a fixed list (design Part B). A pass gives the refs to publish (the ticket's branch when T is not S, and each new ticket's branch), the new commits, the new tickets' IDs, S's status (the status the run began at) and T's status. Any error reading the clone refuses.

K-16. **The identity rule.** An address whose part after the last `@` is `manyhands.invalid`, in any ASCII case, is the factory's, and its author is never a person. Workers commit as `<worker> <noreply@manyhands.invalid>` and the dispatcher as `Manyhands Factory <noreply@manyhands.invalid>` (RFC decision 12).

K-17. **The approval check's inputs.** The dispatcher's clone, the ticket's ID, the publication remote's name, T (the commit the close's preview names), P (the published primary the close will merge with), the governing workflow, and the store's records as an interface: whether a commit was seen from the remote, whether the factory published it, and the status the run that published it began at. The ticket's published branch must exist and be T or an ancestor of T. A commit's status is the `status` value of the ticket's `ticket.md` at that commit, read as a string after any YAML tag, or none. A person's change is a commit, reachable from T, that the factory did not publish and whose author's address is not the factory's (K-16). The check writes nothing to the clone, and K-1 to K-4 apply to it.

K-18. **Steps 1 to 3** (decision 3). A commit sets a status when its status is that value and no parent's is; it changes its status when its status differs from every parent's. The approval candidates are the person's changes seen from the remote that set the approval status. None voids the approval; two of which neither is an ancestor of the other void it; otherwise A is the one every other candidate is an ancestor of. Any person's change, seen from the remote or not, that is not A, is not an ancestor of A, changes its status and does not end at the approval status, revokes the approval. Following T's parents while they carry the close status reaches the commits that set it; each must have been published by a run that began at the approval status, as the records say, and must have A as an ancestor.

K-19. **Step 4** (decisions 2 and 6). B is the merge base of T and P. X is A's tree when A is B or has B as an ancestor; otherwise the file-by-file merge of A's and B's trees over their merge base. The file-by-file merge takes, for each path, the side that differs from the base, either side when they agree, and, when both sides changed a regular file and the modes resolve (equal, or one side keeps the base's, which takes the other's), libgit2's file merge of the contents; anything else, a path that is a file on one side and a folder on the other, or a file merge that is not clean, is a conflict, which voids the approval with the path. Comparing T with X, the conforming comments of the ticket (`.manyhands/comments/<ID>/<comment ID>.md`) are left out on both sides; the ticket's `ticket.md` must have the same mode on both and, when both parse, the same raw front matter without `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since` (a null value, an empty `deps` and an absent key alike, and `deps` compared as a set) and the same body, and otherwise the same bytes; every other path the same version. The first path that differs voids the approval. Then the file-by-file merge of T and P over their merge base must have no conflict (decision 6). No attribute file, merge driver or rename detection takes part.

K-20. **Step 5 and the answer.** T's status must be the one the workflow attaches `close` to; a workflow with no `close` voids the approval. After K-1 and the published-branch check of K-17, the steps run in the order 1, 2, 5, 3, 4. The answer is the approval's commit and its author when it holds, or the step, the reason and the commit or path when it is void.

## Acceptance And Exit Evidence

| ID | Requirement | Proof (planned; nothing run yet) |
| --- | --- | --- |
| A1 | K-1 to K-4 | Library tables: a clean clone passes; each of grafts, a shallow file, a replace ref, alternates, a commit-graph file and folder refuses; a missing commit, tree and blob, a wrong object type, each malformed tree (duplicate, a file and a folder of one name, unsorted, `..`, a name with `/` or `\`, a bad mode, a `.git` alias); each bound with its row at the limit passing and one past it refusing; no merge base and a criss-cross (Tasks 2 to 5) |
| A2 | K-9 | Library table of folds and collisions: case, NFC against NFD, final sigma, a trailing dot and space, `.Manyhands`, `MANYHA~1` and another short-name shape at the root, `.git` with an HFS+ ignorable code point, `.git::$INDEX_ALLOCATION`, `GIT~1`, `GITMOD~1`, a folder against a file, a name that is not UTF-8, and distinct names passing (Tasks 3 to 5) |
| A3 | K-16 | Library table of addresses, and the desktop's existing suggestion tests unchanged and green (Task 1) |
| A4 | K-5, K-7, K-8, K-15 | Library tables of rules 2 and 1: every ref and commit refusal, a ref outside `refs/heads/` ignored, an unpublished S, a T that does not descend from S or comes from another branch, a published commit with a future time as a parent, and a clean run's answer (Tasks 2, 3 and 6) |
| A5 | K-6, K-10, K-12, K-13 | Library tables of rules 3, 4 and 5: a primary change taken in passes, a dropped one under `.manyhands/` refuses, each allowed and refused change under `.manyhands/` including raw-key rows (`queue: 7`, `worker` without `worker_since`), comment and document IDs and their times, a moved document, and the special names (Tasks 4 and 5) |
| A6 | K-11, K-14; the RFC's attack table | Library tables of rule 7 and of every new commit, and the attack table: an "ours" merge, a merge of an old commit restoring a reserved status, a deleted comment, a forged comment author, a hand-built merge tree, an octopus merge, a parent from another ticket's branch, a case-folded path, a non-regular `ticket.md`, a planted ticket on the assigned branch, a ticket branch reset to an old published commit, a slash-named tree entry, a `.git` folder and a `.gitmodules` added and removed again in intermediate commits; a document edited on the ticket's branch passes (RFC decision 17); `.gitattributes` and `.gitmodules` refuse (Task 6) |
| A7 | K-17, K-18, K-20 | Library table of steps 1, 2, 3 and 5: an approval that holds, none, two concurrent, a worker's, the factory's or an unseen commit not counting, a person's revocation after the approval, one on a parallel line merged later and one not seen from the remote (decision 3), a person's merge from a stale checkout that keeps the approval, a close status set by a run that began elsewhere or before the approval, a status that is not the close status, a stale published branch (Task 7) |
| A8 | K-19 | Library tables of the file-by-file merge and of step 4: field, comment, `deps` order and clean primary-merge changes keep the approval; a title, body or other file change, a conflict, a rename on one side with an edit on the other, a file against a folder, a primary that moved and conflicts with T, an empty merged file, and a both-sides change with `merge=union` in the clone's attributes each give their answer (Task 8) |
| A9 | Scope item 7 | The security-focused review's findings and their resolution in the ledger (Task 9) |
| A10 | Scope item 8 | The RFC and PRD amendments (Task 9) |
| A11 | AGENTS.md gates | Static gates and the fast tier once at review-ready; no SSH target, since no path in AGENTS.md's table changes; native CI only after merge and only with the owner's dispatch (Task 10) |

## Product-Owner Decisions

Decisions 1 to 4 of 2026-12-06, answering the planning questions; 5 to 7 of 2026-12-06, after the reviews of revision 1:

1. **Net effect, plus every commit's status and reserved fields** (2026-12-06). The guard judges paths on the run's net result, as RFC decision 7 says, and also checks the ticket's status and reserved fields on every new commit, so PRD `MH-DISPATCH-003`'s "any of its commits" holds for them. A run that sets a reserved status in one commit and undoes it in a later one is refused. Chosen over the net effect only, which would have needed the PRD amended.
2. **Step 4 merges file by file** (2026-12-06). The approval check merges each path three ways itself and uses libgit2's file merge, which reads no attributes, where both sides changed a file; a conflict, a binary file or a mode clash voids the approval, and there is no rename detection, so a file renamed on one side and edited on the other voids it and a person approves again. Chosen over libgit2's tree merge with its attributes shut out, which the operator's global Git setup could break for every close.
3. **"Set" and "later" by history** (2026-12-06). A commit sets a status only when no parent already has that value, and any person's status change that is not an ancestor of the approval revokes it, including one made on a parallel line before the approval and merged later. A false revocation costs a re-approval. Chosen over the order in which the dispatcher first saw the changes.
4. **The outline and its rules** (2026-12-06). The owner had the documents written from the outline presented in chat and the twelve rules it listed: commit-graph files refuse (K-1); one merge base (K-4); missing objects refuse (K-2); "regular" is mode `100644` (K-10); commit times within the run (K-8); path folding with `icu_normalizer` (K-9); `.gitattributes`, `.gitmodules` and `.git` names refuse (K-9, K-12); the guard reads the published refs itself (K-5); a new ticket's ID must be unknown (K-11); the ticket's branch must be returned (K-7); the comment folder (K-10); step 3's setters come after the approval (K-18). Revision 2 bounds the committer's time only, as the RFC says, since an author time carried over by a cherry-pick is not the run's (design R-5).
5. **An "ours" merge is refused** (2026-12-06). Rule 3 compares T with the file-by-file merge of S and the primary, so a merge that drops a primary change is the agent's change: refused under `.manyhands/`, allowed elsewhere as work under review (rule 5). Chosen over the RFC's literal rule 3, which passes it and leaves the reviewer to notice that the branch reverts the primary's changes.
6. **The close's merge is checked** (2026-12-06). Step 4 also merges T with the primary the close will merge with, file by file, and any conflict voids the approval, so a person merges the primary and approves again. Chosen over leaving it to the close, whose merge reads gitattributes and could combine conflicting changes nobody reviewed.
7. **The hardening refusals** (2026-12-06). Malformed trees and wrong object types (K-2); bounds on size (K-3); S published and T descending from it (K-7); every ticket file in every new commit, not only the ticket's own (K-14); a new ticket with no reserved field and with its `ticket.md` (K-11); and new comments and managed documents with unknown IDs (K-10, K-12, K-13). Each can only refuse a run, names its reason, and has a test row.

## Known Limits

- A run that passes through a reserved status, or changes a reserved field and restores it, is refused, though it leaves nothing behind (decision 1).
- An agent's merge of the ticket's published branch, when a person published to it during the run, counts that person's changes as the agent's: under `.manyhands/`, in the status and in the reserved fields they refuse the run. The dispatcher merges such changes itself after the guard.
- A cherry-pick of a person's commit keeps that person as author and is refused (K-8); an agent must make its own commit.
- A file renamed on one side and edited on the other, merged after the approval, voids it (decision 2), as do both sides changing one file where git's attributes would have merged it, a file on one side against a folder on the other, and a primary that moved since and conflicts with the ticket (decision 6).
- A person's status change on a parallel line, merged after the approval, revokes it even when it was made first (decision 3). A status change a person commits by hand in the dispatcher's clone revokes it too.
- A criss-cross history between a ticket's branch and the primary refuses every run and voids every approval on it until a person merges the primary (K-4).
- Commit times are a sanity bound only: a worker can choose any committer time within the run, and any ID time within it.
- Folding covers case (character by character, not full case folding, so `ß` and `ss` differ), NFC and trailing dots and spaces, and for special names the HFS+ and NTFS aliases Git knows, not every file system's rules. A root entry shaped like an NTFS short name (`ABCDEF~1`) is refused, legitimate or not.
- A repository whose primary holds two names that fold alike in one folder, a name that is not UTF-8, a short-name shape at its root or a malformed tree has every run refused until a person fixes the primary.
- A commit-graph file in the clone, written by `git gc` or `git maintenance`, refuses every run and every approval until it is removed.
- The bounds of K-3 refuse a run, or void an approval, on a repository or run beyond them, among them a changed `.md` file under `docs/` over 1 MiB.
- The approval check reads the ticket's status at every commit reachable from T, so its time grows with the repository's history.
- A worker's refs outside `refs/heads/` (a tag, a stash) are ignored and lost.
- A new ticket's `slug`, `parent` and `deps` are not checked: a duplicate short code is a relationship problem a person sees.
- An approval made by a commit not yet seen from the remote does not count, so a person's approval reaches the factory only once the dispatcher has fetched it.
- A merged `ticket.md` (step 4, when both sides changed it) is compared by bytes, since the merged content is hashed, not kept: a field-only difference there voids the approval.

## Open Questions

None. The owner answered seven on 2026-12-06 (decisions 1 to 7).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | The PRD refuses a run for "any of its commits"; the RFC judges the net effect | decision | Decision 1 | PRD `MH-DISPATCH-003`; RFC decision 7 |
| Planning research | `git2` cannot turn off attribute merge drivers | decision | Decision 2 | Design F-9, F-10 |
| Planning research | "Set the status" for a merge, and "later" in step 2 | decision | Decision 3 | RFC "The approval check" |
| Planning research | The RFC's rule 3 does not refuse an "ours" merge, which its attack list names | decision | Decision 5; K-6 | RFC rule 3 and "Testing" |
| Planning research | libgit2 trusts a commit-graph file without reading the commits | ruling | K-1; decision 4 | Design F-11 |
| Planning research | libgit2's merge base picks one of several by commit time | ruling | K-4; decision 4 | Design F-12 |
| Planning research | NFC needs a crate | ruling | `icu_normalizer`, without its default features; design R-6 | Design F-14 |
| Planning research | The store is Cycle 06's | ruling | `FactoryRecords` (K-17); obligations on Cycle 06 | Cycle 04 Explicit Exclusions |
| Planning research | The RFC's example blocks are read by Cycle 04's tests | ruling | The amendments leave them alone (design D-1) | Design F-16 |
| Review of revision 1, source and feasibility | 2 Blocking (`cargo add` with default features adds two crates; rows whose reasons rule 1 pre-empts), 7 Important (the object cache hides a removed object; dead code in tasks; a missing tree read as an absent file; `merge_bases`' NotFound is ambiguous; a revwalk error names no commit; `MergeFileResult::content` on an empty result; `add_frombuffer` on an unbacked index), 8 Minor | settled and ruling | All applied: design F-11 and F-14 corrected, F-17 to F-22 added; the per-commit check moved last (K-15); design R-13 to R-25; plan fixture rules | Findings checked against the source |
| Review of revision 1, contract and consistency | 0 Blocking, 9 Important (unreachable rows; unseen revocations not recorded; decision 4 misstated; Departures incomplete; no raw-key rows; rule 7 gaps; no bounds; obligations on Cycle 06 missing; no row for a T that is not new), 10 Minor, 5 owner questions | decision, settled and ruling | Decisions 5 and 7; Departures completed; rows added; obligations 1 to 8; Task 3 split; amendments before the security review | Findings checked against their authorities |
| Review of revision 1, adversarial | 1 Blocking (trees whose names alias paths, and modes libgit2 and C Git read differently), 7 Important (expansion, depth and size; refs not bound to the pass, and T need not descend from S; other tickets' files in intermediate commits; reserved fields on new tickets; colliding comment IDs; the records' meaning; the close's own merge), 8 Minor, 6 false refusals | decision, settled and ruling | Decisions 6 and 7; K-2, K-3, K-7, K-13, K-14; obligations 1, 5 and 6; step 2's "changes" counts any parent with a status (K-18); committer time only; a commit without the ticket's file allowed; null equal to absent | Findings checked against the source |
| Review of revision 2, scoped re-review | 0 Blocking, 10 Important (a file and a folder of one name; rule 2's descent check pre-empting a missing parent; rows another step answers first; dead code across tasks; the bounds rows needing the snapshot; `file_merge` before libgit2 is initialised; a NUL in a ref name panics; the entry count refusing healthy repositories; large files under `docs/`; other tickets' files after a primary merge), 9 Minor | settled and ruling | All applied: K-2, K-3, K-7, K-14; the descent check from the enumerated commits; rows corrected; items moved to the task that first uses them; `libgit2_sys::init` | Findings checked against the source |
| Review of revision 2, adversarial | 0 Blocking, 6 Important (memory and time not bounded; the entry count undefined; a file and a folder of one name; intermediate `.git`, `.gitmodules` and `.gitattributes`; NTFS short names for `.manyhands` and the special files; a moved document refused), 12 Minor (the close not bound to T and P; stale-checkout merges revoking; canonicalised `deps`; other tickets' files; large documents; ref binding; new ticket revival and ID times; known-ID gaps; libgit2 initialisation; a file against a folder in merges; the records' meaning; cherry-picks) | ruling | K-2, K-3 as required outcomes with a design checkpoint (plan Task 3), K-7, K-9, K-11, K-12, K-14, K-15, K-18 (a status change differs from every parent's, as revision 1 had it, so a stale checkout's merge does not revoke), K-19; obligations 1, 2, 4, 6 and 7 | Findings checked against the source |
