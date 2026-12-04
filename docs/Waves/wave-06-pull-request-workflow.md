---
id: 01M86QA59F7N2DFWTDP5ST2QAW
title: 'Wave 06: Pull-request workflow'
manyhands_managed: true
manyhands_kind: document
---
# Wave 06: Pull-request workflow

## Theme

Manyhands writes straight to the primary branch in four places: enabling an existing repository, `document promote`, `ticket close` and `repo sync` (Share main). A team that changes its primary branch only through pull requests cannot accept that: the push bypasses review, or a protected branch refuses it. The owner's work repositories are like this, and at least one of them has a primary branch that is not named `main`. This Wave lets each of those steps end in a published branch that a person merges through a pull request, and makes the desktop name the real primary branch. Today's direct path stays available.

Design came first. vh-k12ka's exploration became the [Pull-Request Mode RFC](../RFC/pull-request-mode.md), approved by the owner on 2026-11-24, and the implementation is six Cycles filed from it. vh-c97se is Cycle 02. vh-fk279 does not depend on the design and can be done at any time.

Each ticket is one Cycle with its own branch and worktree. Tick a ticket's last box when `ticket close` has merged it.

## Design

### vh-k12ka: Expose save, commit, push and merge as separate verbs

- [x] Which steps become their own verbs: only recording and withdrawing a closure; the other separate steps are deferred (RFC decision 1)
- [x] How a repository chooses direct or pull-request mode, and which is the default for an existing repository
- [x] What promote and close publish in pull-request mode, and what state the item is in while its pull request is open
- [x] How Manyhands learns that a pull request was merged, and what it cleans up afterwards
- [x] Closure invariants: when `closed_at` and `closed_by` are recorded, the consent digest, the remote reservation and leases
- [x] What repo sync does when the primary cannot be pushed
- [x] Whether Manyhands opens the pull request itself or leaves that to the person: a link only
- [ ] Progress reporting for long steps, in human mode and the desktop: not covered, deferred with the separate steps
- [x] The desktop's surface for each step
- [x] RFC approved by the owner
- [ ] Reviewed and closed

## Implementation Cycles

Filed 2026-11-24 from the approved RFC, one ticket per Cycle. Cycle 01's plan (approved 2026-11-24) adds no interim guard: close, promote and remote selection keep their direct behaviour in a pull-request repository until their own Cycles, and no release ships until Cycle 04. Cycles 02, 03 and 04 depend on Cycle 01, Cycle 05 depends on Cycles 03 and 04, and Cycle 06 depends on Cycles 02 to 05.

### Cycle 01, vh-c2dtj: Pull-request setting, link builder and pull-only repo sync

- [x] `integration` and `[forge]` in the configuration, with `format_version = 2`
- [x] Forge recognition and the default mode
- [x] Link builder (the record of given links moved to Cycle 03)
- [x] Pull-only `repo sync`, and `primary_has_local_commits`
- [x] The repository's mode and forge shown in `repo inspect` and `repo list`
- [x] Reviewed and closed

### Cycle 02, vh-c97se: Onboarding an existing repository on a branch for a pull request

- [x] Decided: nothing works on this machine while the setup branch is unmerged (RFC decision 8)
- [x] Decided: the publication remote selection goes in the setup commit
- [x] `repo enable` can put the setup on its own branch and publish it, leaving the remote's primary unchanged (Add repository moved to Cycle 06)
- [x] After the merge, the next poll brings the repository to the same state as a direct enable
- [x] Setting changes in an enabled repository go through a setup branch, with cancel and abandon (`repo setup-cancel`)
- [x] Tests: library and non-SSH integration tests, and one SSH case
- [x] Reviewed and closed (merged 2026-11-26 at `c56b6ef1`)

### Cycle 03, vh-gy8gz: Ticket close in pull-request mode, the closing state and withdraw

- [x] Decided: the pull-request close, withdraw and the new branch are modes of the existing ticket-closure lifecycle (Cycle 03 decision 13)
- [x] Decided: a ticket whose branch merged before close closes in place while its remote branch survives, and through a new branch holding only the closure when that branch is gone or the ticket has no context (Cycle 03 decisions 1, 6 and 7)
- [x] Decided: a closing ticket stays open for its dependents and is left out of `ticket ready`, `ticket blocked`, `ticket plan` and `ticket critical-path` (Cycle 03 decision 9)
- [x] Close records the closure, publishes and gives the link; `already_closing`; `item sync` gives the link too
- [x] The record of given links (the `pull_request` object comes from Cycle 02)
- [x] The `closing` state, readiness, and the guard on the primary's copy only
- [x] `ticket withdraw-closure`, and the immutability change it needs
- [x] The two-clone race, and the closure-only recovery for a branch merged first
- [x] Tests: library and non-SSH integration tests, and one SSH case
- [x] Reviewed and closed (merged 2026-11-26 at `6bc4b69c`)

### Cycle 04, vh-rphcs: Document promote in pull-request mode

- [x] Promote publishes and gives the link; `already_applied` while the link is outstanding
- [x] A document counts as promoted only by the content proof
- [x] Reviewed and closed (merged 2026-11-27 at `a1aba5d5`)

### Cycle 05, vh-ssepw: After the merge: detection, merged_at, cleanup and surviving branches

- [x] Poll reports items done on the primary, and the dependents made ready
- [x] `merged_at` from the poll's fast-forward range
- [x] A confirmed deletion of a remote branch that survives the merge
- [x] A confirmed manual cleanup when the content proof fails
- [x] A warning when the registered checkout is not on the primary
- [x] Reviewed and closed (merged 2026-11-29 at `7ab4798b`)

### Cycle 06, vh-p7st2: Desktop for pull-request mode

- [x] Add repository: the mode, the forge fields and the remote in one sheet
- [x] Waiting for setup, Closing with Withdraw, and the pull request link actions
- [x] `merged_at`, the "Update <primary>" action and the checkout warning
- [x] The `context cleanup` action, with its preview of what the primary does not hold
- [x] The poll's dispositions `merged` and `unheld` (the desktop shows both as up to date until then, Cycle 05 execution Ruling P-3)
- [x] A closed ticket offers no pull request link
- [x] Reviewed and closed (merged 2026-11-30 at `413fd62b`)

## Desktop copy

### vh-fk279: Desktop copy names the primary branch, not "main"

It touches the same labels as Cycle 06: whichever lands second merges with the other.

- [x] Repository menu, row sentence, sidebar and Activity use the configured primary branch name
- [x] Fallback decided for a primary branch whose name is not known yet
- [x] Desktop behaviour tests for a repository whose primary branch is not `main`
- [x] Reviewed and closed (superseded 2026-11-29; its work merged with Cycle 06, vh-p7st2, 2026-11-30 at `413fd62b`)
