---
id: 01M8PQA6HZSWNKH5XXEQV6C958
item_id: 01M87685PKX0TF007VW1MB1RGJ
created_at: 2026-11-30T17:16:20.737925385Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-11-30. The branch is at `9aa4d555` (the code at `a4b1da50`, then the ledger) and holds main at `4d5590d7`, which has not moved. Since the checkpoint after Task 12: Task 13 (`33668a5f..76d01323`, Operations: Resume opens the verb's own dialog, and Abandon for a cleanup), Task 14 (`c59c8b42`, the RFCs, Cycles 02 to 05 and the skills say what the desktop now offers), and Task 15 (the gates, the fast tier, the final review and its fix wave). The ledger is `docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-execution.md`, and the Cycle document's Acceptance rows A1 to A12 now read passed, each with its tests.

Static gates: check, fmt, clippy `--all-targets --all-features`, and the desktop release lint (`clippy --features desktop --bin manyhands`) are clean at `a4b1da50`.

Fast tier, once at `c59c8b42`: 6,688 s (1 h 51 min; the run itself drove the load average to about 31). All 27 integration targets passed. `--lib`: 2,029 passed, and 1 failed under load but passes alone (`changed_identity_at_the_hook_is_external_change`, a library test this branch doesn't touch). `--bins`: 2,056 passed and 6 failed. Five pass alone: the three known scheduler flakes, `pull_request_failures`, and `a_withdraw_rows_conflict_follows_on_as_the_withdraw`, whose cause the fix wave found and fixed in the test. One, `primary_words_name_the_configured_primary`, was stale: Task 1 wrote it before Task 2 took Share off a first-time setup's menu (R-9). The fix wave corrected it (I-4). After the fix wave the desktop binary's whole suite ran again at `a4b1da50`: 2,061 passed and 4 failed in 2,063 s. The four were the three scheduler flakes and `pull_request_failures`, and each passes alone from the same build. I-4's test and K166's passed. No SSH-tier target applies: the change is under `src/desktop/`, plus docs and skills.

Final review (Opus 5.5) of the whole branch: ready to merge with fixes, with 0 Critical. One fix wave (`55dbc6e6..a4b1da50`, 11 commits) closed I-1, I-2, I-4 and M-1 to M-8:
- A first-time Cancel setup… now drops the selection instead of leaving a "no longer registered" row.
- The RFC's and Cycle 02's notes now say an unpublished setup offers no link, and Cycle 04's departure names this Cycle and the follow-on vh-5qq1g.
- The lifecycle words moved into the copy files.
- A withdraw's conflict reached from Activity is worded as the withdraw's.
- Four duplicated predicates are shared.
- The dialog titles take their path from the shown answer.
- The cleanup offers' tooltips name the configured primary and remote.
- Dead code is removed, except one parameter kept (item 4 under your decisions), and stale comments are corrected.
- A queued edit no longer triggers an extra refresh.

Each behavior fix was shown red first. A scoped re-review found all 11 addressed and nothing new broken.

Test edits: the approved E-1 to E-11 and E-5b. The additive edits E-12 to E-18, logged under the Cycle's test-edit approval (Rulings 0-4 and 0-5). In the fix wave, seven existing tests, each logged in the ledger, none removed or weakened: `cancel_setup_submits_repo_setup_cancel` (a helper extracted), `a_withdraw_rows_conflict_follows_on_as_the_withdraw`, `lp2_every_place_knows_a_lifecycle`, `primary_words_name_the_configured_primary`, `cleanup_offer_words`, `the_scheduler_keeps_the_setup_link` with `the_scheduler_keeps_the_checkout_problem`, and `cleanup_offers_follow_the_last_attempt`.

Your decisions, none of which blocks the review:
1. I-3, test time: `pull_request_outcomes` takes about 337 s, and `pull_request_failures` 73 to 104 s. I propose a follow-on ticket that splits them into model tables, without creating it until you say so.
2. Ruling 15-2, saving first: the header's Clean up… saves an open tab's unsaved edits before it opens, while Activity's Clean up opens without saving them. The reviewer recommends that both open without saving, because saving commits the edit into the branch the cleanup is about to delete. Nothing has changed yet.
3. M-9: the cleanup's Ask labels the remote branch's tip "Shared tip:". Keep it or reword it.
4. Rulings 15-4 and 15-5: these are parked as one small commit. I recommend making it before merge, because of `pull_request_failures`:
   - `state_label`'s `path` parameter, dead in production but asserted across every path by `pull_request_stage_words`;
   - two inline strings that predate this branch ("Saving…" in `progress.rs`, "Share with the remote" in `view/lifecycle/outcome.rs`);
   - two field docs in `model/operations.rs` that name only `repo remove`;
   - `view/conflict/entry.rs`'s `kind_of`, which duplicates `states::dto_kind`.
   - `pull_request_failures`, a test this branch added, fails its two F7-7 replay rows under the binary's own parallel load. It failed in both whole runs and passes alone. A fix makes those rows wait for the replayed answer, which changes only the test.

Words for your eye:
- the cleanup's titles, step, outcome lines and five stop sentences;
- "Clean up <short>?" and the cleanup's lead line;
- "the branch" on a reopened or resumed cleanup, whose answer names only the primary;
- "Remove the copy on this computer";
- "Withdrawing the closure…";
- the `setup_pending` words, now in direct mode too (R-27);
- a document's "Reached <primary>" fact during a new edit of a merged document;
- "Closed at" and "Closed by" beside "Lifecycle: Closing" in a closing ticket's details (Task 5);
- "Abandon" in a row against "Abandon…" in a menu;
- "Nothing to do." on a stranded cleanup row;
- the titles of a row whose item has no name;
- the add sheet's notice while an add waits for its Retry (Ruling 4-3);
- Part F's outcome and title words (R-18);
- "Approve…" and "Approve <short> for a pull request?" (R-19);
- a withdraw's `ticket_closed` line (Ruling 6a-8).

Two places where the code departs from the design, accepted at the final review:
- The Add sheet's mode preset is tested through the sheet, not in a window-free model table (Task 4).
- A stranded cleanup under a live holder offers no Abandon until the holder is gone (Ruling 13-1a).

Rulings I made, in order, each with what it costs if wrong:

- **0-1** The design stands. In pull-request mode `publishing` no longer passes `Merge`, so the dialog stops saying "Merged into <primary>"; Tasks 7, 8 and 11 pin this with rows. If wrong: a cleanup outcome saying "Merged into <primary>".
- **0-2** The workspace pushes the repository's `integration` mode to the item pane beside `primary_branch`, via `TabContent::share_remotes` in Task 5. If wrong: one more pushed field, a second path to the summary.
- **0-3** Task 4 shows the library's message in the add sheet for `unlock_required`, `no_selected_key` and `transport_unavailable`, and Activity offers recovery actions; no Unlock or key-clearing Retry is added. If wrong: a person must find the way on in Activity.
- **0-4** E-15 is adopted as an additive edit: a first-time setup's cancel is `gone`, and the test assertions are broadened to cover a second unregistering request. If wrong: an assertion broadened that the owner may want narrow.
- **0-5** E-12 to E-14, E-16 and E-17 are adopted as named additive edits; E-16 and E-17 apply only if their condition arises, and the implementer records which. If wrong: none.
- **1-1** In a pull-request repository, a pull-only update's failures read "Couldn't update <primary>…"; `Published` and `NoRemote` keep their words, since a pull-only update never publishes. If wrong: a failure says "update" where the owner wanted "share".
- **1-2** The item pane's busy-holder label keeps the direct words until Task 5 pushes the mode to the pane. If wrong: a pull-request repository's busy label says "Share" for four tasks.
- **1-3** A first-time setup's row reads "Share <target>…" in direct words; Task 2 takes Share and Update off a pending setup's menu. If wrong: none.
- **1-4** `BranchDeleted` and Conflict keep their words, as a pull-only update cannot reach them; key and host tails stay as they are. If wrong: the owner may want "share" reworded in an update's stop, a copy change.
- **1-5** From Task 2 on, each dispatch repeats the rule that every table row is shown red by one run per stub; Task 1's red runs are not repeated. If wrong: none for Task 1's code, which review approved.
- **2-1** `every_intent` gains `RepoSetupCancel` (43 to 44) from Task 2, and the expected-commands list gains it plus the five commands Task 0 named; Tasks 4, 9 and 11 add the rest. If wrong: none.
- **2-2** The pending-setup menu order stands: sentence, state action, Check now, link items, Cancel setup, Share where offered, Open folder, Settings, Remove; the design names items, not order. If wrong: a reorder, a copy-table change.
- **2-3** A cancel answered `already_applied` with no data keeps its schedule until the next list read drops it, because no `unregistered` answer can be read. If wrong: a schedule kept a few seconds longer than needed.
- **2-4** A first-time setup's cancel that unregisters was not routed through `mark_removed` in Task 2, leaving it for the final review. The final review made it I-1, now fixed (`077722e2`): the selection goes with the repository. If wrong: nothing left; settled by the fix.
- **2-5** Task 3 boxes `Inspected` in `Read::Polled` and drops the `large_enum_variant` lint allowance, since Task 3 grows `Inspected` anyway. If wrong: none.
- **3-1** A first-time setup's sentence gains Part D's sentence only once it is published; an unpublished setup has no schedule and so nothing to show. If wrong: none.
- **4-1** The `busy` row is dropped from Task 4's tests: the worker's retry waits 100 ms of real time, which the Global Constraints forbid. If wrong: none.
- **4-2** A host stop on adding a repository reads "Approve host" with Retry in Activity, the existing `host.approve` words; "Check host…" belongs to Share's outcomes. If wrong: none.
- **4-3** The add sheet's notice shows for pull-request adds only, and also while an add waits for its Retry; a direct add is unchanged. If wrong: a notice shown while "Adding…" still reads; final review can triage.
- **4-4** A configured direct folder may still choose another remote or Keep, and the remote select sends that choice as today; only the enable sends `None`. If wrong: none.
- **6a-1** A branch-record answer (pull-request close, new branch, withdraw) that committed takes the item's created context out as a save does, so its release on leave is not refused. If wrong: a context kept a little longer.
- **6a-2** A branch-record answer that committed but did not publish is heard as `Heard::Saved { kind: Ticket }`, so the ticket reads unshared and Share… acts from it. If wrong: none.
- **6a-3** (amended) NO_RECORD never shows for an answer whose commit was written; Prepare again is withheld on such an answer only where the library's route does not name `PrepareAgain`. If wrong: none.
- **6a-4** A withdraw's `recording` lights ShareBranch, the withdraw's own second step, since mapping it to a step the path lacks lights nothing. If wrong: a step lit a moment early.
- **6a-5** In a pull-request repository, `Lifecycle` data is read by the row's verb or the mode first, not as a direct answer; this departs from LP8's literal order. If wrong: none.
- **6a-6** Decision 10's rows keep the withdraw's "Withdrawn on <branch>." beside the close's "Recorded on <branch>." and the library's second way out, Open repository details…. If wrong: one more button.
- **6a-7** A resume answer carrying data of any variant whose operation is a listed lifecycle row of the item is kept; a resume answer with no data stays `Resumed`, as today. If wrong: none.
- **6a-8** A withdraw's `ticket_closed` has one header and one line for both sources: "<primary> or the ticket's shared branch already holds a closure, so it can't be withdrawn." If wrong: a line slightly wider than either case, a copy change.
- **6b-1** Ruling 6a-7's keeping applies to a listed lifecycle row in either mode. The final review verified it inert in direct mode: a direct binding's stop never carries `Synchronization` data. If wrong: a direct resume shows its run's own words, which is today's reading.
- **6b-2** Appendix C section 7 gains the patterns `lifecycle_verb(`, `lifecycle_item(`, `LifecycleVerb::`, `SheetSource::Approve`, `SheetSource::lifecycle` and `published_item(`, plus the production files they match. If wrong: a longer list.
- **6b-3** The windowed places K44 to K62 and K88 stay pinned through the shared decision until the end-to-end tests of Tasks 9 and 11 run them per verb. If wrong: a place that stops asking the intent goes unseen until Task 9.
- **6c-1** The scan's lock-words pattern gains `lock_words_of`, `locked_text_of` and `lock_held`, and its allow-list the production files they match, as 6b-2 did. If wrong: a longer list.
- **6c-2** A pull-request promote that committed but did not publish is heard as `Saved { kind: Document }`, and a pull-request resume with `Synchronization` data that committed as `Saved`; both pinned by rows. If wrong: an item reads unshared that the owner may have read as shared.
- **7-1** `steps_by_kind` and `stage_step` take a `LifecyclePath` (direct, pull-request close, new branch, pull-request promote, withdraw, cleanup) instead of the design's "verb and `pull_request: bool`". If wrong: none in behaviour; only a different signature.
- **7-2** `Operations::verb_of` gives a resumed operation its lifecycle row's verb, and `Row::path` reads it, so a resumed close or promote shows pull-request words; its title still reads "Finishing an operation in <repo>…". If wrong: a resumed run's title stays generic, a copy change.
- **7-3** `Reach::of` ignores `past(Merge)`, `past(SharePrimary)` and `past(MarkClosed)` for a branch record's answer, so the lit step never reads such an answer as integrated. If wrong: a branch record that did integrate would light one step late; the library never sends one.
- **7-4** The scan gains `LifecyclePath::`, `without_preview(` and `Plan::`, and its allow-list gains exactly `view/settings/keys/render.rs`. If wrong: a longer list.
- **8-1** A pull-request close's no-data `recovery_required` reads as F7-16a history guidance when the held plan names the existing branch, and as F7-23 Failed for a new branch or no preview held. If wrong: a new-branch or resumed unresolved-history stop shows Failed without guidance.
- **8-1a** (amends 8-1) With a written commit the no-data stop reads as F7-23 on any path; with nothing written and the existing-branch plan held, as F7-16a; otherwise as today (F7-18). If wrong: a stop before the record began on the existing branch reads as the history stop.
- **8-2** A new branch's `ok` with `publication` null keeps "Sharing is pending: share the ticket to finish.", since design Part F item 7 gives it to a pull-request close's `ok` on any path. If wrong: one extra line on a rare answer.
- **9-1** Ruling 8-1a holds for the withdraw: a no-data `recovery_required` with nothing written and a withdraw plan held reads as F7-39a history guidance; with a written commit as F7-23 Failed; otherwise as today. If wrong: a stop before the record began reads as the history stop.
- **9-2** A withdraw's `ContextTicketClosed` reads F7-37's wider line ("<primary> or the ticket's shared branch already holds a closure…"); only `AlreadyClosed` reads the narrower one, since the data cannot tell the sources apart. If wrong: a line slightly wider than F7-37 asks for that source.
- **9-3** Minor 1 and 2 (the spec gaps) and Minor 4 (a test letting the real library run an unconfirmed withdraw) enter the fix round, since every pull-request lifecycle answer must be canned. If wrong: none.
- **9-4** Activity's row reads its path in LP8's order: the answer's data first, then `Operations::verb_of`, then the mode, so a settled resumed pull-request row keeps its own words after its row leaves the list. If wrong: none.
- **9-5** The dropped "2 running, hidden" check enters fix round 2, since K179 asks for the lock words at every place and phase. If wrong: none.
- **11-1** A cleanup's `pending: recovery_required` keeps words that name no cause; its Stopped stage in the dialog and Activity names the stop's own cause for other codes, with that code's offers. If wrong: the words change again; no structure depends on it.
- **12-1** The files outside Task 12's File Map row stand, because LP6 needs a request source and a list read's `changed_at` that the listed models lack. If wrong: the source moves; the filter's rows stay.
- **13-1** A listed cleanup row at `abandoned` with no live holder is stranded: the library lists an abandoned cleanup only while its reservation holds, and a live holder's operation is not this desktop's to abandon. If wrong: a stranded row under a live holder offers no Abandon until it does not.
- **13-1a** (amends 13-1) "Stranded" is the library's, a listed cleanup at `abandoned`, for words and lock alike; the live-holder exclusion applies only to the Abandon offer's `abandoned` arm. If wrong: a stranded row under a live holder reads stopped while offering no Abandon.
- **13-2** K163's Activity route is fixed by taking the follow-on's verb from the listed row of the sheet's operation (`LifecycleVerb::of_row`) when the sheet's source holds no request, keeping K83's row. If wrong: the follow-on's verb source moves.
- **15-1** One fix wave takes I-1, I-2, M-1 and M-2 to M-8 after the fast tier ends; I-3, M-9 and owner's-eye items go to the owner at review-ready, I-3 as an uncreated follow-on ticket. If wrong: a slow test stays in the fast tier until the follow-on lands.
- **15-3** I-4 joins the fix wave as a test fix: its case is edited to pin that a first-time setup's menu has no Share (R-9) while the target's name still reaches the primary words. If wrong: a first-time setup's menu again lacks a Share the owner wanted; one line in `menu.rs`.
- **15-2** Task 12's Activity "Clean up" opens without saving an open tab's edits; this goes to the owner with the reviewer's recommendation (open the header's Clean up… with no save first), with no code change now. If wrong: none until the owner decides.
- **15-4** No second fix wave: M-6a (`state_label`'s `path` parameter, dead in production but asserted by `pull_request_stage_words`) and the re-review's four out-of-scope items (two inline strings that predate the branch, two stale field docs, one duplicate helper) are parked for the owner, offered as one small commit. If wrong: those stay until a later edit; none changes behavior.
- **15-5** `pull_request_failures`' F7-7 replay rows fail under the binary's own parallel load in both whole runs, and pass alone. They go to the owner with 15-4's small commit, recommended before merge, not into a second fix wave. If wrong: every later fast tier shows one more flake until it is fixed.

Next: your review. After approval, tell me which status the ticket should end with. I will commit and save it, prepare the close and show you the preview before confirming. D-5 (the Wave 06 checklist, these three documents' status, and their promotion) waits for your go-ahead, as does native CI after the merge.