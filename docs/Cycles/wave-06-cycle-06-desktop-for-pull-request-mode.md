---
id: 01M8KMM4E2ZGKEJF7D7ZAC49W3
title: 'Wave 06 Cycle 06: Desktop For Pull-Request Mode'
manyhands_managed: true
manyhands_kind: document
---
# Wave 06 Cycle 06: Desktop For Pull-Request Mode

Ticket: vh-p7st2 (`01M87685PKX0TF007VW1MB1RGJ`), branch `manyhands/ticket/01M87685PKX0TF007VW1MB1RGJ`. Wave: [Wave 06](../Waves/wave-06-pull-request-workflow.md). Design: [Cycle 06 design](../plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-design.md). Plan: [Cycle 06 implementation plan](../plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-implementation.md). Folded in: vh-fk279 (`01M84H83Q65MCH42FYBS1WR5WP`, decision 3).

Status: **approved**, 2026-11-29 (decision 7): revision 4, with the approval's edits in revision 5. Revisions 1 and 2 had two independent reviews each and revision 3 one; revision 4 and revision 5's edits have not been independently reviewed. Nothing has been built or run for this Cycle.

Revision history:

- Revision 1 (Cycle document `41c8bb6c`, design `6f3de8ea`, plan `e0db7d9a`): first draft, after the owner's decisions 1 to 6.
- Revision 2 (Cycle document `3fe09e4c`, design `a3e587af`, plan `865ddcda`): two independent reviews of revision 1 (source and feasibility: 2 Blocking, 9 Important, 13 Minor; contract, consistency and completeness: 1 Blocking, 14 Important, 21 Minor), each finding checked against the source or its authority before it was applied.
- Revision 3: a scoped re-review (1 Blocking, 4 Important, 12 Minor) and an adversarial round (1 Blocking, 6 Important, 8 Minor) of revision 2. Both rounds found blockers in the same mechanism, the desktop's scattered treatment of a request as a lifecycle, so revision 3 states it as required outcomes (design Part K, LP1 to LP11) with a test-first sweep at Task 6, as the planning skill directs.
- Revision 3 (Cycle document `fe27931a`, design `c2140cef`, plan `a29d4835`) had a scoped re-review with an adversarial look at Part K (1 Blocking, 5 Important, 10 Minor).
- Revision 4: its findings. The blocker was again in the lifecycle plumbing, the sweep's coverage, so revision 4 widens the sweep and adds an end-to-end test per new verb and a source scan, and does not rewrite the mechanism. Not independently reviewed.
- Revision 4 (Cycle document `e3b6c28b`, design `edefb3b0`, plan `824a9513`) was approved by the owner (decision 7).
- Revision 6 (Task 6a's checkpoint): decisions 9 to 12 and their Review Record row; the design's matching amendment. Not independently reviewed as documents; the checkpoint's tables they rest on had an independent check.
- Revision 5: the approval's edits only: decisions 7 and 8, the status lines, the follow-on ticket's name, and vh-fk279's closure moved to approval. Not independently reviewed.

## Purpose And Authority

This is the sixth and last Cycle of Wave 06. It gives the desktop everything Cycles 01 to 05 gave the command line. Add repository chooses how changes reach the primary, by pull requests or directly, with the forge fields and the remote in the same sheet, and shows a folder's existing mode as it is. A repository waiting for its setup to merge says so and offers its pull request page, its link and a way to cancel. A ticket whose closure only its branch holds reads Closing and, in a pull-request repository, offers Withdraw. A pull-request close or promote shows its own steps and words and ends with its link, and the item keeps offering the link while it is outstanding. A closed ticket and a promoted document show when they reached the primary. A context that is done on the primary while its remote branch survives, or that holds work the primary lacks, is offered Clean up. The repository row warns when the registered checkout is not on the primary. Every label names the configured primary branch, "Share development" or, in pull-request mode, "Update development".

Authorities, in order:

1. The [Pull-Request Mode RFC](../RFC/pull-request-mode.md), approved 2026-11-24 and merged as `0db9124d`, as amended by Cycles 03 to 05: sections "Desktop", "The pull request link", "Onboarding and setting changes", "Provisional closure", "Repo sync in pull-request mode", "After the merge" and "Checkout not on the primary"; decisions 9 and 11.
2. This Cycle's Product-Owner Decisions, below.
3. AGENTS.md, including its Testing Strategy and local test gate (desktop-only changes need only the fast tier).
4. The [desktop RFC](../RFC/desktop-information-architecture-and-editor.md), amended by this Cycle (design D-1).
5. The Cycle documents of [Wave 06 Cycle 02](wave-06-cycle-02-pull-request-onboarding.md) (the enable's contract for a configured folder and a pull-request folder, the setup record, `repo setup-cancel`, K-4 and K-9), [Cycle 03](wave-06-cycle-03-pull-request-close.md) (the closing state in both modes, the branch records, withdraw, R-22's compile-level arms, K-5), [Cycle 04](wave-06-cycle-04-pull-request-promote.md) (the pull-request promote, decision 12, K-7 and K-10) and [Cycle 05](wave-06-cycle-05-after-the-merge.md) (`merged_at`, the dispositions `merged` and `unheld`, `context cleanup`, the checkout problems, K-13, K-18); and the desktop Cycles [Wave 04 Cycle 05a](wave-04-cycle-05a-frame-add-repository-and-unlock.md) (the Add repository sheet) and [Cycle 05b](wave-04-cycle-05b-close-and-resolve.md) (the lifecycle dialog's stages and titles).

## Entry Evidence And Dependency Boundary

| Gate | State |
| --- | --- |
| RFC approved and on main | `0db9124d`, 2026-11-24 |
| Ticket branch holds current main | `origin/main` `05b73b56` merged at `af80f5bb` (merged, not rebased; published) |
| Dependencies | vh-c97se (Cycle 02, at `c56b6ef1`), vh-gy8gz (Cycle 03, at `6bc4b69c`), vh-rphcs (Cycle 04, at `a1aba5d5`), vh-ssepw (Cycle 05, at `7ab4798b`): all closed and merged |
| Folded in | vh-fk279: no code on its branch (one ticket checkpoint) |
| Other branches touching `src/desktop/` | none at `05b73b56` |
| Overlapping open tickets | vh-hrbr4 and vh-0aka2 (Cycle 05's follow-ons, library only, untouched); vh-tmghg (Cycle 04's leftovers, library only) |
| Deployments in pull-request mode | none: this repository is direct mode and Manyhands is not yet used at work |

## Scope

1. **The primary's name** (design Part A, decision 3): every label and sentence that names the primary branch uses its configured name; the repository action is "Share <primary>" in direct mode and "Update <primary>" in pull-request mode; `repo sync`'s `primary_has_local_commits` gets its own words with the commits it names.
2. **Add repository** (Part B): the mode choice, preset by the RFC's decision 9, for a folder with no configuration; a configured folder's mode shown as it is; the forge fields for a remote the library does not recognise; in pull-request mode one enable that carries the remote, the mode and the forge, and its refusals' own words.
3. **A pending setup** (Part C): the row of a first-time setup and of a setting change, published or not, with "Open pull request page", "Copy link" and "Cancel setup…" (the confirmed `repo setup-cancel`), and words for a lifecycle prepare that `setup_pending` refuses.
4. **The checkout warning** (Part D): the row says when the root is not on the primary or not clean.
5. **The closing state** (Part E): a third lifecycle state in the desktop's model, with words and header actions by mode.
6. **The lifecycle dialog's pull-request paths** (Part F): the pull-request close, the close through a new branch, the pull-request promote, withdraw and the cleanup, each with its own steps, stage words, titles, outcomes and failures, the link at the end, and "Approve…" in place of "Approve and merge…" in a pull-request repository; every place the desktop treats a request as a lifecycle knows the new ones.
7. **Withdraw closure…** (Part F): the confirmed `ticket withdraw-closure` from a closing ticket's header in a pull-request repository.
8. **The item's link** (Part G): a Pull request action on an item whose `show` gives a `pull_request`; none on a closed ticket.
9. **`merged_at`** (Part H): on a closed ticket's and a document's facts and details.
10. **Clean up** (Part I): offers for the dispositions `merged` and `unheld`, and from a closed ticket's header, running the confirmed `context cleanup`.
11. **Operations and the lifecycle plumbing** (Parts J and K): lifecycle rows named by their command, Resume and a resend after a restart into the right request and dialog, Abandon for a cleanup, and every answer of a lifecycle request reaching the dialog, Activity and the lock.
12. The amendments to the desktop RFC, the Pull-Request Mode RFC, Cycles 02 to 05 and the shipped skills (design D-1 to D-6).

## Explicit Exclusions And Downstream Obligations

- **`repo inspect`'s listing of outstanding links** (Cycle 04 decision 12): deferred to the follow-on ticket vh-5qq1g (`01M8M2Y06QV19AY13M601VD8B9`) (decision 1), filed at approval. The desktop offers each item's link from the item.
- **Arrival rows** (the poll's `merged` list in Activity): none (decision 2). An arrival shows as the item's new state, its `merged_at` and its dependents' readiness.
- **Changing an enabled repository's mode or forge in the desktop** (decision 4): the CLI's `remote select` with `integration` or `forge` and the skills cover it. The desktop shows the pending change it starts, whichever front end started it. The desktop's Select cannot start one: it names no mode or forge, and a pull-request repository's change must keep its remote (Cycle 02 Contract 8).
- **No library, CLI, schema or golden change.** Every library call this Cycle makes is public on main today (design Baseline Facts). Outside `src/desktop/` the Cycle edits documents and the shipped skills only. The fast tier is the whole test gate (AGENTS.md, "Desktop-only and drafts changes").
- **No appearance tests.** Tests read model state, actions, enablement, the words a model gives and what a service receives.
- **No real pull-request lifecycle in a desktop test.** No non-SSH publication remote can be selected (RFC, Testing), so every pull-request answer and preview a desktop test meets is canned, and no test reaches the network (design R-29).

**Notes left on other tickets at approval** (the planning skill's step 9): vh-fk279 has a comment naming this Cycle as where its work is, and is closed as superseded (decision 8); the follow-on ticket vh-5qq1g (`01M8M2Y06QV19AY13M601VD8B9`) holds its scope (Cycle 04 decision 12) and acceptance, and Task 0 records its ID in the ledger.

## Departures From The RFC And Earlier Cycles

- The RFC's "The clone that gave a link keeps it in its registry, so that `repo inspect` … and the desktop can offer it again", as Cycle 04's decision 12 put it into this Cycle: the desktop offers a link from its item only, and `repo inspect`'s listing moves to a follow-on ticket (decision 1).
- The RFC's "Forge fields appear when the remote is not recognised": the desktop asks for the forge's kind and web address, not the `pull_request_url` template, which stays the CLI's (design R-5).
- The RFC's "A repository whose checkout is not on the primary says so on its row": for a repository the desktop's scheduler reads, as of its last read (design R-8, K-5).
- The RFC's "repo enable … answers with the link" in the desktop: the Add sheet closes when its enable finishes, as every confirmation does, so the link is offered from the repository's row, which reads "Waiting for setup to merge" from then on (design R-33).
- The desktop RFC's "Promotion and closure confirmation MUST enumerate the entire branch's effects": a pull-request close or promote integrates nothing, so its confirmation lists its steps, the branch, the remote and the tip that is shared, and the forge's pull request shows the changes (design R-35, D-1).
- Wave 04 Cycle 05a's Add repository leaves a repository added when a step after the enable fails: a pull-request enable that the library refuses (`remote_primary_missing`, `primary_has_local_commits`, `remote_already_set_up`) ends its setup unregistered, so nothing is added (Cycle 02 Contract 4; design Part B item 6).
- Cycle 05's K-13 ("the desktop reads the same `pull_request`"): until this Cycle no desktop code read an item's `pull_request`; it now does, and a closed ticket's is null (design D-4).
- Cycle 03's note on the lock (a new-branch record holds its ticket from `confirmed`): the operation list does not tell a new-branch record from a close at `confirmed`, so the desktop leaves that step unlocked (design R-26, K-4).

## Required Contract

1. **(owner's eye)** Every label, sentence and request name that names the primary branch uses the repository's configured name: the repository menu, the row sentence, the sidebar, Activity and the request labels. A first-time setup's name is its pull request's target; with no name known the words say "the primary branch". In a pull-request repository the repository action is "Update <primary>", and in a direct one "Share <primary>". A `repo sync` refused with `primary_has_local_commits` says that the primary has commits the remote lacks, lists their summaries, and says to move them to a branch for a pull request.
2. **(owner's eye)** In Add repository, for a folder with no configuration, choosing a remote shows how changes reach the primary, "By pull request" or "Directly", preset by the library's default for the remote (decision 9). A remote the library does not recognise shows the forge's kind and web address; choosing a kind moves the preset to "By pull request" unless the person chose the mode. "Keep on this computer" is direct, with no choice. In pull-request mode the sheet sends one enable carrying the remote, the mode and the forge, and no remote selection after it. A direct add sends today's requests unchanged. For a folder with a valid configuration, the sheet shows its mode (and a pull-request folder's remote) as the configuration says, offers no choice of them, and sends today's requests, whose enable only registers. A pull-request enable refused with `remote_primary_missing`, `primary_has_local_commits` or `remote_already_set_up` says why, in its own words, in the sheet, which stays open as for any failed add, and in Activity's row for the add; nothing is added.
3. **(owner's eye)** A repository with a published first-time setup reads "Waiting for setup to merge", and its menu offers the link actions of Contract 6, "Cancel setup…" and Check now, and not Share or Update. An unpublished one reads "Setup not published yet", says to cancel it and add the repository again, and offers "Cancel setup…" only. A setting change keeps the row's state and adds a sentence that a setting change is waiting to merge (published) or is not shared yet (unpublished), and offers the link actions (published) and "Cancel setup…". "Cancel setup…" runs the confirmed `repo setup-cancel`. A lifecycle prepare refused with `setup_pending` says that a setting change has not merged yet and that the request waits until a check sees it on the primary.
4. **(owner's eye)** A repository whose root is not on the primary, or on it with changes, reads "Not on <primary>" or "<primary> has changes" on its row, with a sentence that merges into the primary are not noticed until the root is back on it with no changes, when nothing more urgent (Can't open, Needs fixing, Checking, Locked, Needs attention) applies. A pending first-time setup's row adds the same sentence, since its activation waits on the root too.
5. **(owner's eye)** A ticket whose closure only its branch holds reads Closing: its pill, a list marker, and its facts. It is listed under Open, and counts as open wherever the desktop asks, as the library's `--closure open` and readiness count it. Its dependents read "Waits for closing ticket: <names>". In a pull-request repository its facts say "recorded by <who> on <when>, waiting for its pull request to merge into <primary>" ("…, not shared yet" while its publication is pending), and its header offers "Withdraw closure…" in place of "Close ticket…". In a direct repository its facts say "recorded by <who> on <when>, not yet merged into <primary>", and its header keeps "Close ticket…", which finishes it. Edit is offered as for an open ticket in both.
6. **(owner's eye)** In a pull-request repository, "Close ticket…" and "Approve…" (in place of "Approve and merge…") show the pull-request path's own steps, stage words and titles in the lifecycle dialog and in Activity: no merge into the primary, no sharing of the primary. Each finishes with the link actions: "Open pull request page" and "Copy link" when the link has a URL, otherwise the sentence "Open a pull request from <source> into <target>" and "Copy branch name". `already_closing` reads "Already closing" and a promote's `already_applied` "Already approved", each with the same link; a promote whose primary already holds the document says so, with no link. The close through a new branch lists what the primary does not hold and the old copy's removal before it is confirmed. A promote that meets a deleted remote branch says so and offers Republish… as its way out. Stale consent, holds, stops and blockers behave as in the direct dialog, with the library's words.
7. **(owner's eye)** "Withdraw closure…" runs the confirmed `ticket withdraw-closure` in the lifecycle dialog; its outcome says the closure is withdrawn and that the pull request stays open on the forge; a withdraw with nothing to withdraw, or of a closure the primary already holds, says so.
8. **(owner's eye)** An item whose `show` gives a `pull_request` (an open or closing ticket, a document while its link is outstanding) offers the link actions of Contract 6 from its header. A closed ticket offers none.
9. **(owner's eye)** A closed ticket's facts say when it reached the primary (`merged_at`) where known, after when its closure was recorded; a document's facts say when it reached the primary where known. Where `merged_at` is null nothing more is said than today.
10. **(owner's eye)** A poll that reports a context `merged` offers "Clean up…" for it in Activity, and one that reports `unheld` offers "Review and clean up…", each with words naming why. The item header offers "Clean up…" for a ticket the primary holds as closed while its context remains and no lifecycle record of it is unfinished; a document is offered Clean up from the poll's `merged` only, because a document's `merged_at` is also set while a new edit of it is in progress. Clean up runs the confirmed `context cleanup` in the lifecycle dialog, which lists what the primary does not hold and what goes (the remote branch at its tip, the copy on this computer). The automatic retirement after a poll acts on `closed` and `promoted` only, as today.
11. **(owner's eye)** An unfinished lifecycle record is named by its command (closing, approving, withdrawing a closure, cleaning up); its Resume opens the dialog of that command, also after a restart, when the request is sent again as the command it was; and a cleanup record that this desktop is not running, before its delete was observed or stranded, offers "Abandon…", whose answer the desktop shows. Every answer of a lifecycle request, a resumed one included, reaches the dialog, Activity and the lock (design Part K).
12. Direct mode keeps its requests, dialogs, steps and outcome words, with these changes, which apply in both modes because the library's behaviour does: the primary's name (Contract 1), the checkout warning (Contract 4), the closing state's words (Contract 5), `merged_at` (Contract 9), the Clean up offers (Contract 10), and the lock and operation words by command (Contract 11). No library, CLI, schema or golden changes.

## Acceptance And Exit Evidence

| # | Contract | Proof | Status |
| --- | --- | --- | --- |
| A1 | 1 | A table of the words for a repository whose primary is `development`, `main` and unknown, in both modes: the menu, the sidebar's set-up item, the row sentence, Activity's request and outcome rows and its main Share button; `repo sync`'s `primary_has_local_commits` outcome with two commits, complete and not | planned |
| A2 | 2 | Add repository's model: the preset per remote (recognised forge, unrecognised, none), the forge fields' effect, the mode once chosen, a configured direct folder with a GitHub remote and a configured pull-request folder; the requests sent in each case, read from the submitted intents with the enable's job canned; the three refusals' words in Activity's row | planned |
| A3 | 3 | The row's state, sentence and menu for a first-time setup published and not, and a change published and not; the link actions read from the scheduler's inspection; Cancel setup… submits `RepoSetupCancel`; the `setup_pending` words for each lifecycle verb | planned |
| A4 | 4 | The row for a root on another branch and dirty, a clean one, its precedence against the states before it, and the setup row's sentence | planned |
| A5 | 5 | Closing in every model that maps the closure state, in both modes: list filter, counts and marker, field suggestions, pill, facts (and publication pending), dependents and their reasons, the header's actions | planned |
| A6 | 6 | Canned pull-request previews and answers through the lifecycle dialog: steps per path and their lighting by stage, running words and titles, outcomes and link actions, `already_closing`, `already_applied` with and without a link, the new branch's list, `remote_branch_deleted`, a stale confirm, a resumed run without its preview; Activity's lines for the same answers | planned |
| A7 | 7 | Withdraw closure… offered by mode and submitted; its canned outcomes, `already_applied` and `ticket_closed` | planned |
| A8 | 8 | The header's Pull request action for a ticket open with a link, closing with a link, and a document with and without; Open and Copy read through the test platform's opened URL and clipboard | planned |
| A9 | 9 | The facts and details of a closed ticket and a document with and without `merged_at` | planned |
| A10 | 10 | The attempt summary's cleanup list, the offers and their words for `merged` and `unheld`, the header's Clean up rule (a closed ticket with a context and no unfinished record; never a document), and a canned cleanup through the dialog with its failures | planned |
| A11 | 11 | Design Part K's outcomes LP1 to LP11 as tables, with a row for each place Task 6a's sweep lists, an end-to-end test per new verb, the source scan; operation rows of each command, their words, the dialog Resume opens, a resend after a restart for each verb, and Abandon for a cleanup | planned |
| A12 | 12 | The request tests of design E-1 with the three new requests; the direct lifecycle tests unchanged; the static gates; the fast tier once at review-ready | planned |

## Product-Owner Decisions

Decisions 1 to 12 are of 2026-11-29; decisions 9 to 12 were made at Task 6a's checkpoint, when the sweep found answers and a step the design had no row for.

1. **`repo inspect`'s listing of outstanding links is deferred to a follow-on ticket.** The desktop offers each item's link from the item, as `ticket show` and `document show` give it. This amends Cycle 04's decision 12 and K-10. Chosen over doing it in this Cycle, which needs a library read with the per-item outstanding rule, a `repo inspect` field, its schema, human output and goldens, and over dropping it from the RFC.
2. **No arrival rows.** The desktop does not list the poll's `merged` arrivals: an arrival shows as the item's new state (Closed, or no longer offered for approval), its `merged_at`, its dependents' readiness, and the retirement or Clean up offer that follows. Chosen over rows from both poll paths, which needs a new public read of a poll's recorded arrivals because the automatic poll's report carries none, and over rows from Check now only, which would differ between the two paths.
3. **vh-fk279 is folded into this Cycle.** Every label names the configured primary, in both modes, and vh-fk279 closes with this Cycle (amended by decision 8: it is closed at approval). Chosen over keeping it separate, which would have two branches change the same strings.
4. **Changing an enabled repository's mode or forge stays out of the desktop.** The CLI's `remote select` with `integration` or `forge`, and the skills, cover the conversion of the owner's work repository; the desktop shows any pending change and offers its link and its cancellation. Chosen over Settings › Remotes gaining the mode and forge fields.
5. **The design outline was approved for drafting** ("write them"): Parts A to J as outlined in chat, one Cycle, the repository side (Parts A to D) before the items (Parts E to J).
6. **Managed documents.** These documents are authored as Manyhands managed documents and published with `item sync`, so the owner reviews them in the desktop; the execution ledger stays on the ticket branch (the owner's instruction from Cycle 02's planning, 2026-11-25).
7. **The documents are approved and implementation is authorized**, as recommended: revision 4 (Cycle document `e3b6c28b`, design `edefb3b0`, plan `824a9513`); rulings R-41 (a refused pull-request add says why in the Add sheet, which stays open, and in Activity) and R-42 (a resend after a restart is rebuilt from the row's command, with K-11) as written; the named test edits E-1 to E-11 and E-5b; and subagent-driven execution, with Sonnet 5.5 at high effort as the implementer and the most capable model for Task 6a's checkpoint and the final review. The follow-on ticket of decision 1 is vh-5qq1g (`01M8M2Y06QV19AY13M601VD8B9`).
8. **vh-fk279 is closed at approval as superseded**, not with this Cycle: its status is `superseded`, a comment names this Cycle as where its work is, and it is closed with `ticket close` (its branch held only its ticket and that comment). Its scope stays in this Cycle (decision 3, design Part A, Acceptance A1), and the Wave 06 document's entry for it is ticked at this Cycle's closure (design D-5). This amends decision 3.
9. **Lifecycle answers with no row take the nearest existing row** (Task 6a, OS-1, OS-2, OS-4). A pull-request close's or new branch's `ticket_closed` reads as the withdraw's row ("Already closed", no link, no Prepare again); `remote_branch_deleted` of a close, a new branch or a withdraw reads as the promote's ("Its branch was deleted"), with Prepare again for a close or new branch and Republish… for a withdraw; the rare stops (an index step owed, unresolved history, a refused old-copy removal, a cleanup's host stop, a cleanup stopped at a completed step) take today's Failed handling with its Retry, guidance or credential offers, and none says that nothing was kept. Chosen over today's generic Failed for all, which reads a close someone else merged as a failure and gives a deleted branch no way on.
10. **A close or withdraw whose publication remote changed while it ran offers Share…** (Task 6a, OS-3): the path's Failed title, "Recorded on <branch>." when its commit was written, "The remote changed, so the branch wasn't shared: share the ticket to finish.", and Share… (the item's share request), with no Prepare again; the ticket reads unshared meanwhile. Chosen over the same words with no button.
11. **A resumed pull-request close, promote or withdraw that stops on a conflict or a host shows the stop as its own run does** (Task 6a, OS-5), with Review changes… and Check host: the plumbing keeps a resume's answer whenever its operation is a listed lifecycle row of the item, whatever its data, and the dialog finds the conflict's operation itself. Chosen over a known limit, in which a resumed run showed only the library's message and code.
12. **A pull-request promote's steps are Save and one step, "Bring in <primary> and share the branch with <remote>"** (Task 6a, D1), lit from `connecting` to `pushing` and done when the branch is published or current: a pull-request promote reports no `recording` or `publishing`, so the design's separate share step could never light (R-17's rule). Chosen over keeping two steps, one of which never lights.
## Known Limits

- K-1: The desktop reports no arrivals (decision 2): a merge shows only as the item's state, its `merged_at` and its dependents' readiness.
- K-2: `repo inspect` does not list outstanding links (decision 1).
- K-3: The desktop does not change an enabled repository's mode or forge (decision 4).
- K-4: A close through a new branch at its `confirmed` step holds its ticket, but the operation list does not tell it from a close at that step, so the desktop leaves the ticket editable, and a save there is refused by the library and shows its refusal; and a new-branch close resumed without its preview shows the close's steps until its answer names the path (design R-26, LP8).
- K-5: The checkout warning is read by the scheduler at its registration reads and after its automatic polls, so a checkout changed between them shows at the next; a repository the scheduler does not poll (no SSH publication remote and no pending setup) is not warned, as Cycle 05's K-15 says for `repo inspect`.
- K-6: A document is offered Clean up only when a poll reports it `merged`. One squashed and then moved on reads `current` or `remotely_deleted` (Cycle 05's K-6), so the desktop offers it no Clean up; the CLI's `context cleanup` ends it.
- K-7: A setup recorded but not published offers "Cancel setup…" only (Check now is listed disabled): cancelling and adding the repository again is the desktop's way on; the same request sent again from the CLI also continues it.
- K-8: A link with no URL offers "Copy branch name", not a page.
- K-9: `merged_at` is shown as the library gives it, as the facts show `closed_at` today.
- K-10: The desktop offers no `pull_request_url` template; a forge other than the four kinds needs the CLI.
- K-11: A withdraw listed before its reservation row exists has no command in the operation list, so its row reads as a close until the row appears; one stopped there is resent as a close after a restart and refused `request_mismatch`, and the CLI's same request finishes it (design R-25, R-42).

## Open Questions

None at this revision. The rulings the approval message named for the owner's eye were R-11, R-13, R-18, R-19, R-33, R-34, R-35, R-41 and R-42; they are approved as written (decision 7).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | `repo inspect`'s link listing, assigned here by Cycle 04 decision 12, needs library code | decision | Deferred to a follow-on ticket (decision 1) | Owner, 2026-11-29; design Baseline Fact 17 |
| Planning | The automatic poll's report has no `merged` list | decision | No arrival rows (decision 2) | Owner, 2026-11-29; design Baseline Fact 14 |
| Planning | vh-fk279 changes the same strings | decision | Folded in (decision 3) | Owner, 2026-11-29; design Baseline Fact 3 |
| Planning | The owner's work repository is converted by a setting change | decision | Out of the desktop (decision 4) | Owner, 2026-11-29; RFC "Desktop" |
| Planning | `repo list`'s setup link has no URL for a forge read from the remote | ruling | The link comes from the scheduler's inspection (design R-8) | Design Baseline Fact 7 |
| Planning | The lock cannot tell a new-branch record at `confirmed` | ruling | Left unlocked; K-4 (design R-26) | Design Baseline Fact 20 |
| Review round 1, source and feasibility | 2 Blocking, 9 Important, 13 Minor | — | All resolved in revision 2; see the design's Review Record | This revision; not yet re-reviewed |
| Review round 1, contract and consistency | 1 Blocking, 14 Important, 21 Minor | — | All resolved in revision 2; see the design's Review Record | This revision; not yet re-reviewed |
| Review round 1, contract | A configured folder's enable must not carry a differing mode or remote | correction | Shown as configured, today's requests (design R-31) | Cycle 02 Contract 3; `bind/repo.rs` about 896-913 |
| Review round 1, source | Lifecycle sites that match only close and promote drop the new requests' answers | correction | One `lifecycle_verb` for every site (design R-32, Baseline Fact 22) | `model/operations.rs` about 318-326 and the sites listed |
| Review round 1, source | A confirmation closes when its request finishes, so the Add sheet cannot show the setup's link | ruling | The row offers it (design R-33) | `view/confirm.rs` about 549-567 |
| Review round 1, contract | A closing ticket in a direct repository would get pull-request words and Withdraw | ruling | Words and actions by mode (design R-34) | RFC "Provisional closure", Cycle 03 decision 11 |
| Review round 1, contract | The desktop RFC's MUST on enumerating a branch's effects | ruling | A recorded departure for the pull-request paths (design R-35, D-1) | Desktop RFC, "Discussion, lifecycle and recovery" |
| Review round 1, source | The stages each path reports, which Task 6 was to settle | correction | Read from the source into design Baseline Fact 24; the steps follow it (R-17) | `bind/lifecycle.rs` about 274-304, `closure/new_branch.rs` 1-13, `promotion/cleanup_run.rs` about 1103 |
| Review round 1, contract | The shipped skills say the desktop's actions are Cycle 06's | correction | Amended (design D-6) | `skills/manyhands-repositories/SKILL.md` about 154 |
| Review round 1, contract | The named test edits were deferred to Task 0 | correction | Enumerated from a sweep at planning (design E-1 to E-11, with E-5b); Task 0 re-checks them | Design, Named Edits |
| Review round 2, scoped re-review | 1 Blocking, 4 Important, 12 Minor | — | Resolved in revision 3; see the design's Review Record | This revision; not independently reviewed |
| Review round 2, adversarial | 1 Blocking, 6 Important, 8 Minor | — | Resolved in revision 3; see the design's Review Record | This revision; not independently reviewed |
| Review rounds 1 and 2 | Blockers in the same mechanism, the lifecycle plumbing, each round | settled | Required outcomes LP1 to LP11 and Task 6's test-first sweep (design Part K, R-32) | The planning skill, step 7 |
| Review round 2, scoped | The Add sheet has nowhere to say a refusal | ruling | Activity's row (design R-41, revision 3) | `view/workspace/add_sheet.rs` about 433-484 |
| Review round 3 | 1 Blocking, 5 Important, 10 Minor | — | Resolved in revision 4; see the design's Review Record | This revision; not independently reviewed |
| Review round 3 | A refused add leaves the sheet open and silent | ruling | The sheet shows the refusal too (design R-41) | `view/workspace/add_sheet.rs` about 476-480 |
| Review round 3 | A resend read the request off the worker | ruling | Rebuilt from the row's verb; K-11 (design R-42) | `services/resends.rs` about 381-419 |
| Review rounds 1 to 3 | Blockers in the same mechanism each round | settled | Required outcomes, widened sweep, end-to-end tests per verb and a source scan; not rewritten again (design Part K, R-46) | The planning skill, step 7 |
| Approval | Revision 4, its rulings, the named edits and the execution method | decision | Approved as recommended (decision 7); revision 5's edits not independently reviewed | Owner, 2026-11-29 |
| Approval | vh-fk279's closure, planned for this Cycle's closure | decision | Closed at approval as superseded (decision 8) | Owner, 2026-11-29 |
| Task 6a checkpoint | Answers with no row in Part F item 7 (OS-1 to OS-5) and a pull-request promote step that can never light (D1), found by the sweep and confirmed by an independent check | decision | Decisions 9 to 12 | Owner, 2026-11-29; the execution ledger's Task 6a section (`docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-execution.md`) |
