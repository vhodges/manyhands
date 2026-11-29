---
id: 01M8KMM4E2ZGKEJF7D7ZAC49W3
title: 'Wave 06 Cycle 06: Desktop For Pull-Request Mode'
manyhands_managed: true
manyhands_kind: document
---
# Wave 06 Cycle 06: Desktop For Pull-Request Mode

Ticket: vh-p7st2 (`01M87685PKX0TF007VW1MB1RGJ`), branch `manyhands/ticket/01M87685PKX0TF007VW1MB1RGJ`. Wave: [Wave 06](../Waves/wave-06-pull-request-workflow.md). Design: [Cycle 06 design](../plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-design.md). Plan: [Cycle 06 implementation plan](../plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-implementation.md). Folded in: vh-fk279 (`01M84H83Q65MCH42FYBS1WR5WP`, decision 3).

Status: **draft**, revision 1, 2026-11-29. Not yet independently reviewed. Nothing has been built or run for this Cycle.

Revision history:

- Revision 1: first draft, after the owner's decisions 1 to 5.

## Purpose And Authority

This is the sixth and last Cycle of Wave 06. It gives the desktop everything Cycles 01 to 05 gave the command line. Add repository chooses how changes reach the primary, by pull requests or directly, with the forge fields and the remote in the same sheet. A repository waiting for its setup to merge says so and offers its pull request page, its link and a way to cancel. A ticket whose closure only its branch holds reads Closing and offers Withdraw. A pull-request close or promote shows its own steps and ends with "Open pull request page" and "Copy link", and the item keeps offering the link while it is outstanding. A closed ticket and a promoted document show when they reached the primary. A context that is done on the primary while its remote branch survives, or that holds work the primary lacks, is offered Clean up. The repository row warns when the registered checkout is not on the primary. Every label names the configured primary branch, "Share development" or, in pull-request mode, "Update development".

Authorities, in order:

1. The [Pull-Request Mode RFC](../RFC/pull-request-mode.md), approved 2026-11-24 and merged as `0db9124d`, as amended by Cycles 03 to 05: sections "Desktop", "The pull request link", "Onboarding and setting changes", "Repo sync in pull-request mode", "After the merge" and "Checkout not on the primary"; decisions 9 and 11.
2. This Cycle's Product-Owner Decisions, below.
3. AGENTS.md, including its Testing Strategy and local test gate (desktop-only changes need only the fast tier).
4. The [desktop RFC](../RFC/desktop-information-architecture-and-editor.md), amended by this Cycle (design D-1).
5. The Cycle documents of [Wave 06 Cycle 02](wave-06-cycle-02-pull-request-onboarding.md) (the setup record, the setup poll, `repo setup-cancel`, K-4 and K-9), [Cycle 03](wave-06-cycle-03-pull-request-close.md) (the closing state, the branch records, withdraw, R-22's compile-level arms), [Cycle 04](wave-06-cycle-04-pull-request-promote.md) (the pull-request promote, decision 12, K-7 and K-10) and [Cycle 05](wave-06-cycle-05-after-the-merge.md) (`merged_at`, the dispositions `merged` and `unheld`, `context cleanup`, the checkout problems, K-13); and the desktop Cycles [Wave 04 Cycle 05a](wave-04-cycle-05a-frame-add-repository-and-unlock.md) (the Add repository sheet) and [Cycle 05b](wave-04-cycle-05b-close-and-resolve.md) (the lifecycle dialog's stages).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `0db9124d`, 2026-11-24 |
| Ticket branch holds current main | `origin/main` `05b73b56` merged at `af80f5bb` (merged, not rebased) |
| Dependencies | vh-c97se (Cycle 02, at `c56b6ef1`), vh-gy8gz (Cycle 03, at `6bc4b69c`), vh-rphcs (Cycle 04, at `a1aba5d5`), vh-ssepw (Cycle 05, at `7ab4798b`): all closed and merged |
| Folded in | vh-fk279: no code on its branch (one ticket checkpoint) |
| Other branches touching `src/desktop/` | none at `05b73b56` |
| Overlapping open tickets | vh-hrbr4 and vh-0aka2 (Cycle 05's follow-ons, library only, untouched); vh-tmghg (Cycle 04's leftovers, library only) |
| Deployments in pull-request mode | none: this repository is direct mode and Manyhands is not yet used at work |

## Scope

1. **The primary's name** (design Part A, decision 3): every label and sentence that names the primary branch uses its configured name; the repository action is "Share <primary>" in direct mode and "Update <primary>" in pull-request mode; `primary_has_local_commits` gets its own words with the commits it names.
2. **Add repository** (Part B): the mode choice, preset by the RFC's decision 9; the forge fields for a remote the desktop does not recognise; in pull-request mode one enable that carries the remote, the mode and the forge, answered with the setup's link.
3. **A pending setup** (Part C): the row of a first-time setup and of a setting change, each with "Open pull request page", "Copy link" and "Cancel setup…" (the confirmed `repo setup-cancel`), and words for a close or promote that `setup_pending` refuses.
4. **The checkout warning** (Part D): the row says when the root is not on the primary or not clean.
5. **The closing state** (Part E): a third lifecycle state in the desktop's model, its pill, list marker, facts and dependents' words.
6. **The lifecycle dialog's pull-request paths** (Part F): the pull-request close, the close through a new branch, withdraw, the pull-request promote and the cleanup, each with its own steps and outcome, the link at the end, and "Approve…" in place of "Approve and merge…" in a pull-request repository.
7. **Withdraw closure…** (Part F): the confirmed `ticket withdraw-closure` from a closing ticket's header.
8. **The item's link** (Part G): a Pull request action on an item whose `show` gives a `pull_request`; none on a closed ticket.
9. **`merged_at`** (Part H): on a closed ticket's and a promoted document's facts and details.
10. **Clean up** (Part I): offers for the dispositions `merged` and `unheld`, and from the item, running the confirmed `context cleanup`.
11. **Operations** (Part J): lifecycle rows named by their command, Resume into the right dialog, and Abandon for a cleanup.
12. The amendments to the desktop RFC, the Pull-Request Mode RFC and Cycles 04 and 05 (design D-1 to D-4).

## Explicit Exclusions And Downstream Obligations

- **`repo inspect`'s listing of outstanding links** (Cycle 04 decision 12): deferred to a follow-on ticket (decision 1), filed at approval. The desktop offers each item's link from the item.
- **Arrival rows** (the poll's `merged` list in Activity): none (decision 2). An arrival shows as the item's new state, its `merged_at` and its dependents' readiness.
- **Changing an enabled repository's mode or forge in the desktop** (decision 4): the CLI's `remote select` with `integration` or `forge` and the skills cover it. The desktop shows the pending change it starts, whichever front end started it.
- **No library, CLI, schema or golden change.** Every library call this Cycle makes is public on main today (design Baseline Facts). The fast tier is the whole test gate (AGENTS.md, "Desktop-only and drafts changes").
- **No appearance tests.** Tests read model state, actions, enablement, the words a model gives and what a service receives.
- **No real pull-request lifecycle in a desktop test.** No non-SSH publication remote can be selected (RFC, Testing), so every pull-request answer and preview a desktop test meets is canned (design R-29).

**Notes to leave on other tickets at approval** (the planning skill's step 9): vh-fk279, that it is folded into this Cycle and closes with it; the new follow-on ticket, its scope (Cycle 04 decision 12) and acceptance.

## Departures From The RFC And Earlier Cycles

- The RFC's "The clone that gave a link keeps it in its registry, so that `repo inspect` … and the desktop can offer it again", as Cycle 04's decision 12 put it into this Cycle: the desktop offers a link from its item only, and `repo inspect`'s listing moves to a follow-on ticket (decision 1).
- The RFC's "Forge fields appear when the remote is not recognised": the desktop asks for the forge's kind and web address, not the `pull_request_url` template, which stays the CLI's (design R-5).
- The RFC's "A repository whose checkout is not on the primary says so on its row": for a repository the desktop's scheduler reads, as of its last read (design R-11, K-5).
- Cycle 05's K-13 ("the desktop reads the same `pull_request`"): until this Cycle no desktop code read an item's `pull_request`; it now does, and a closed ticket's is null (design D-4).
- Cycle 03's note on the lock (a new-branch record holds its ticket from `confirmed`): the operation list does not tell a new-branch record from a close at `confirmed`, so the desktop leaves that step unlocked (design R-26, K-4).

## Required Contract

1. **(owner's eye)** Every label, sentence and request name that names the primary branch uses the repository's configured name: the repository menu, the row sentence, the sidebar, Activity and the request labels. A first-time setup's name is its pull request's target; with no name known the words say "the primary branch". In a pull-request repository the repository action is "Update <primary>", and in a direct one "Share <primary>". A `primary_has_local_commits` refusal says that the primary has commits the remote lacks, lists their summaries, and says to move them to a branch for a pull request.
2. **(owner's eye)** In Add repository, choosing a remote shows how changes reach the primary, "By pull request" or "Directly", preset by the library's default for the remote (decision 9). A remote the library does not recognise shows the forge's kind and web address; filling the kind moves the preset to "By pull request" unless the person chose the mode. "Keep on this computer" is direct, with no choice. In pull-request mode the sheet sends one enable carrying the remote, the mode and the forge, and no remote selection after it; its answer offers the setup's link. A direct add sends today's requests unchanged.
3. **(owner's eye)** A repository with a published first-time setup reads "Waiting for setup to merge", and its menu offers "Open pull request page" (when the link has a URL), "Copy link" and "Cancel setup…", and not Share or Update. An unpublished one reads "Setup not published yet" and offers "Cancel setup…" only. A published setting change keeps the row's state, adds a sentence that a setting change is waiting to merge, and offers the same three. "Cancel setup…" runs the confirmed `repo setup-cancel`. A close or promote refused with `setup_pending` says the setup has not merged yet.
4. **(owner's eye)** A repository whose root is not on the primary, or on it with changes, reads "Not on <primary>" or "<primary> has changes" on its row, with a sentence that merges into the primary are not noticed until the root is back on it with no changes, when nothing more urgent (Can't open, a pending setup, Needs fixing, Checking, Locked, Needs attention) applies.
5. **(owner's eye)** A ticket whose closure only its branch holds reads Closing: its pill, a list marker, and its facts ("recorded by <who> on <when>, waiting for its pull request to merge into <primary>"). It is listed under Open, as the library's `--closure open` lists it. Its dependents read "Waits for closing ticket: <names>". Its header offers "Withdraw closure…" and not "Close ticket…", and Edit as for an open ticket.
6. **(owner's eye)** In a pull-request repository, "Close ticket…" and "Approve…" (in place of "Approve and merge…") show the pull-request path's own steps in the lifecycle dialog, from its preview: no merge into the primary and no sharing of the primary. Each finishes with the pull request link: "Open pull request page" and "Copy link" when the link has a URL, otherwise "Open a pull request from <source> into <target>" and "Copy branch name". `already_closing` reads "Already closing" and a promote's `already_applied` "Already approved", each with the same link; a promote whose primary already holds the document says so, with no link. The close through a new branch lists what the primary does not hold and the old copy's removal.
7. **(owner's eye)** "Withdraw closure…" runs the confirmed `ticket withdraw-closure` in the lifecycle dialog; its outcome says the closure is withdrawn and that the pull request stays open on the forge.
8. **(owner's eye)** An item whose `show` gives a `pull_request` (an open or closing ticket, a document while its link is outstanding) offers "Open pull request page" and "Copy link" from its header. A closed ticket offers none.
9. **(owner's eye)** A closed ticket's facts say when it reached the primary (`merged_at`) where known, after when its closure was recorded; a document's facts say when it reached the primary where known. Where `merged_at` is null nothing more is said than today.
10. **(owner's eye)** A poll that reports a context `merged` offers "Clean up…" for it in Activity, and one that reports `unheld` offers "Review and clean up…", each with words naming why. The item header offers "Clean up…" for a ticket the primary holds as closed while its context remains and nothing locks it; a document is offered Clean up from the poll's `merged` only, because a document's `merged_at` is also set while a new edit of it is in progress. Clean up runs the confirmed `context cleanup` in the lifecycle dialog, whose steps delete the remote branch and remove the copy on this computer and list what the primary does not hold. The automatic retirement after a poll acts on `closed` and `promoted` only, as today.
11. **(owner's eye)** An unfinished lifecycle record is named by its command (closing, approving, withdrawing a closure, cleaning up), its Resume opens the dialog of that command, and a cleanup record offers "Abandon…", whose answer the desktop shows.
12. Direct mode is otherwise unchanged: the same requests, dialogs, steps and words, except the primary's name (Contract 1). No library, CLI, schema or golden changes.

## Acceptance And Exit Evidence

| # | Contract | Proof | Status |
| --- | --- | --- | --- |
| A1 | 1 | A table of the words for a repository whose primary is `development`, `main` and unknown, in both modes: the menu, the row sentence, the sidebar, Activity's request and outcome rows; the `primary_has_local_commits` outcome with two commits | planned |
| A2 | 2 | Add repository's model: the preset per remote (recognised forge, unrecognised, none), the forge fields' effect, the mode once chosen, and the requests sent in each mode, read from the submitted intents | planned |
| A3 | 3 | The row's state, sentence and menu for a first-time setup published and not, and a change; the link actions read from the scheduler's inspection; Cancel setup… submits `RepoSetupCancel`; the `setup_pending` words | planned |
| A4 | 4 | The row for a root on another branch, detached, dirty and clean, and its precedence against the states before it | planned |
| A5 | 5 | Closing in every model that maps the closure state: list filter and marker, pill, facts, dependents and their reasons, the header's actions | planned |
| A6 | 6 | Canned pull-request previews and answers through the lifecycle dialog: the steps per path, their lighting by stage, the outcome and the link actions, `already_closing`, `already_applied` with and without a link, the new branch's list | planned |
| A7 | 7 | Withdraw closure… offered and submitted, its canned outcome | planned |
| A8 | 8 | The header's Pull request action for a ticket open, closing and closed and a document with and without a link; Open and Copy read through the test platform's opened URL and clipboard | planned |
| A9 | 9 | The facts and details of a closed ticket and a document with and without `merged_at` | planned |
| A10 | 10 | The attempt summary's cleanup list, the offers and their words for `merged` and `unheld`, the header's Clean up rule (a closed ticket with a context; never a document), and a canned cleanup through the dialog | planned |
| A11 | 11 | Operation rows of each command: their words, the dialog Resume opens, and Abandon for a cleanup | planned |
| A12 | 12 | `confirmed_agrees_with_prepare_for_every_intent` and `every_intent_builds_its_own_command` with the three new requests; the static gates; the fast tier once at review-ready | planned |

## Product-Owner Decisions

Decisions 1 to 6 are of 2026-11-29.

1. **`repo inspect`'s listing of outstanding links is deferred to a follow-on ticket.** The desktop offers each item's link from the item, as `ticket show` and `document show` give it. This amends Cycle 04's decision 12 and K-10. Chosen over doing it in this Cycle, which needs a library read with the per-item outstanding rule, a `repo inspect` field, its schema, human output and goldens, and over dropping it from the RFC.
2. **No arrival rows.** The desktop does not list the poll's `merged` arrivals: an arrival shows as the item's new state (Closed, or no longer offered for approval), its `merged_at`, its dependents' readiness, and the retirement or Clean up offer that follows. Chosen over rows from both poll paths, which needs a new public read of a poll's recorded arrivals because the automatic poll's report carries none, and over rows from Check now only, which would differ between the two paths.
3. **vh-fk279 is folded into this Cycle.** Every label names the configured primary, in both modes, and vh-fk279 closes with this Cycle. Chosen over keeping it separate, which would have two branches change the same strings.
4. **Changing an enabled repository's mode or forge stays out of the desktop.** The CLI's `remote select` with `integration` or `forge`, and the skills, cover the conversion of the owner's work repository; the desktop shows any pending change and offers its link and its cancellation. Chosen over Settings › Remotes gaining the mode and forge fields.
5. **The design outline was approved for drafting** ("write them"): Parts A to J as outlined in chat, one Cycle, the repository side (Parts A to D) before the items (Parts E to J).
6. **Managed documents.** These documents are authored as Manyhands managed documents and published with `item sync`, so the owner reviews them in the desktop; the execution ledger stays on the ticket branch (the owner's instruction from Cycle 02's planning, 2026-11-25).

## Known Limits

- K-1: The desktop reports no arrivals (decision 2): a merge shows only as the item's state, its `merged_at` and its dependents' readiness.
- K-2: `repo inspect` does not list outstanding links (decision 1).
- K-3: The desktop does not change an enabled repository's mode or forge (decision 4).
- K-4: A close through a new branch at its `confirmed` step holds its ticket, but the operation list does not tell it from a close at that step, so the desktop leaves the ticket editable; a save there is refused by the library and shows its refusal (design R-26).
- K-5: The checkout warning is read by the scheduler at its registration reads and its polls, so a checkout changed between them shows at the next; a repository the scheduler does not poll (no SSH publication remote and no published setup) is not warned, as Cycle 05's K-15 says for `repo inspect`.
- K-6: A document is offered Clean up only when a poll reports it `merged`. One squashed and then moved on reads `current` or `remotely_deleted` (Cycle 05's K-6), so the desktop offers it no Clean up; the CLI's `context cleanup` ends it.
- K-7: A setup recorded but not published offers only "Cancel setup…": the same request, sent again from the CLI, publishes it.
- K-8: A link with no URL offers "Copy branch name", not a page.
- K-9: `merged_at` is shown as the library gives it, as `closed_at` is today.
- K-10: The desktop offers no `pull_request_url` template; a forge other than the four kinds needs the CLI.

## Open Questions

None at this revision.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | `repo inspect`'s link listing, assigned here by Cycle 04 decision 12, needs library code | decision | Deferred to a follow-on ticket (decision 1) | Owner, 2026-11-29; design Baseline Fact 17 |
| Planning | The automatic poll's report has no `merged` list | decision | No arrival rows (decision 2) | Owner, 2026-11-29; design Baseline Fact 14 |
| Planning | vh-fk279 changes the same strings | decision | Folded in (decision 3) | Owner, 2026-11-29; design Baseline Fact 3 |
| Planning | The owner's work repository is converted by a setting change | decision | Out of the desktop (decision 4) | Owner, 2026-11-29; RFC "Desktop" |
| Planning | A remote select in a pull-request repository is unconfirmed and starts a setup change the row did not show | ruling | The row shows a pending change with its link and cancellation (design R-9) | Design Baseline Fact 8 |
| Planning | `repo list`'s setup link has no URL for a forge read from the remote | ruling | The link comes from the scheduler's inspection (design R-8) | Design Baseline Fact 7 |
| Planning | The lock cannot tell a new-branch record at `confirmed` | ruling | Left unlocked; K-4 (design R-26) | Design Baseline Fact 20 |
