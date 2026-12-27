---
id: 01M8KMM5MEX59762M3RSZWQYV9
title: 'Wave 06 Cycle 06 Implementation Plan: Desktop For Pull-Request Mode'
manyhands_managed: true
manyhands_kind: document
---
# Wave 06 Cycle 06 Implementation Plan: Desktop For Pull-Request Mode

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the desktop pull-request mode: the configured primary's name everywhere, Add repository's mode and forge, a pending setup's link and cancellation, the checkout warning, the closing state and Withdraw, the pull-request close, promote and cleanup in the lifecycle dialog with their links, the item's link, `merged_at`, Clean up offers, and lifecycle rows named by their command.

**Architecture:** Desktop-only (`src/desktop/`), using library calls that are public on main, plus document and skill amendments. The scheduler reads `inspect_repository` for the setup link and the checkout problems and keeps them on the repository's schedule, where the row reads them (design Parts C and D). The desktop's treatment of a request as a lifecycle is held to the required outcomes of design Part K, swept at Task 6a and held by tables, end-to-end tests per verb and a source scan, and the lifecycle dialog holds a `Plan` enum of the four preview shapes, from which it takes its steps, words and outcome (Part F). Three new confirmed intents, `RepoSetupCancel`, `TicketWithdrawClosure` and `ContextCleanup`, join the existing request plumbing. One `LinkActions` model serves every link.

**Tech Stack:** Rust, GPUI through `gpui_kit::*`, the desktop's test shell and canned backends.

**Spec:** [Cycle 06 design](2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-design.md) (revision 4), under the [Cycle document](../Cycles/wave-06-cycle-06-desktop-for-pull-request-mode.md) and the [Pull-Request Mode RFC](../RFC/pull-request-mode.md).

Status: **approved**, 2026-11-29 (Cycle document decision 7): revision 4, with the approval's edits in revision 5 (the status, the follow-on ticket's name, vh-fk279's closure). Revisions 1 and 2 had two independent reviews each and revision 3 one; revision 4 and revision 5's edits have not been independently reviewed. Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for Task 6a's checkpoint and the final review. Implementation: **done**: the owner approved the review on 2026-11-30, and the ticket was closed and merged on 2026-11-30 at `413fd62b`.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits E-1 to E-11 (with E-5b), authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M87685PKX0TF007VW1MB1RGJ` on `manyhands/ticket/01M87685PKX0TF007VW1MB1RGJ`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session). Desktop compile checks run as `devenv shell -- cargo check --locked --features desktop-test-support --tests`, on their own.

**Registry.** Never run this branch's desktop or CLI against the owner's registry. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Scope.** Tasks 1 to 13 change only `src/desktop/` and the ledger. Task 14 changes only the documents and skills of design D-1 to D-4 and D-6. No library, CLI, schema or golden change. A step that seems to need one stops for the owner.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --locked --features desktop-test-support --bin manyhands desktop::<module path>::<test> -- --exact`. Cargo takes one filter per run, so each test is its own run. Desktop module paths start with `desktop::`; Task 0 confirms every module path this plan names, and the ledger records any correction.
- Every run must report more than zero tests run. A run of zero is a failed step.
- New test files are declared as `#[cfg(all(test, feature = "desktop-test-support"))] #[path = "…_tests.rs"] mod tests;` beside the module they test, or as a submodule of an existing tests module. Header tests live in `view/item/header_tests.rs`, where `show_read` is.
- Each new test sits at the cheapest layer: a model table with no window first; a shell test only for submission, enablement, the dialog's stages and the link's effects (design, Testing). Variations go in one table per function.
- A pull-request repository in a shell test is a fixture repository whose list entry is replaced by `Workspace::apply_repository_list`, with one `hold_read` for each reread the test expects, or the list applied again after each (every finished request reads the list again). Every pull-request Add test cans or holds the enable's job (`answer_job` or `hold_job`, `JobKind::RepoEnable`), and every pull-request lifecycle answer is canned: no test reaches the network.
- No appearance tests: nothing asserts icons, colours, widths, layout or that a view renders. Focus is read after at least one draw; guards are driven by dispatched actions, never pointer clicks.
- No real waits: canned answers never answer `busy` unless a row asks for it with a held clock.
- The fast tier runs once, in Task 15, with `--no-fail-fast`; after a fix wave, only the targets whose code or tests changed run again. No SSH-tier target runs: no path of AGENTS.md's SSH table changes.

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger. A table's rows are each shown red, by one run per stub. A row that pins unchanged direct behaviour is exempt, and recorded as such.

**Test edits.** The design's named edits E-1 to E-11 and E-5b, and the edits Task 0's sweep finds, under the owner's test-edit approval: each further one logged in the ledger as E-12 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates: a function, field or variant is added in the task that first uses it from production code (a field with no reader fails `clippy -D warnings`), an enum's exhaustive matches get their arms in the task that adds the value, a new intent lands with its rows in the request tests (E-1), and a test row that names an intent lands in the task that adds the intent.

**Code rules.** GPUI only through `gpui_kit::*`, never a glob import. New copy lives in the module's copy file or `model/activity/copy.rs`, never inline; Add repository's copy in `view/add_repository/copy.rs` and its vocabulary table, with "share" for "publish" (design R-30). The dialog's running-title constant `CLOSING` in `view/lifecycle.rs` is not the lock's and does not change.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Tasks 6a and 15, and whenever main moves. Never rebase.

**Publish.** After each task's commit, the orchestrator publishes the branch with `item sync` from the main checkout and checks that `HEAD` equals the remote ticket branch (`git ls-remote origin refs/heads/manyhands/ticket/01M87685PKX0TF007VW1MB1RGJ`).

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 15, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-p7st2 after Tasks 0, 4, 6a (the checkpoint's sweep and tables, before any code of Parts F and K), 12 and at review-ready. Each covers every task since the last one: its commits, the tests that ran, the checkpoints and the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M87685PKX0TF007VW1MB1RGJ --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- Direct mode is unchanged apart from the Cycle document's Contract 12 list: a direct add's two requests, the direct close's and promote's steps, words and outcome lines. Tasks 1, 4, 7 and 8 pin it.
- No pull-request path shows or says a merge into the primary or a sharing of it, and every one that gives a link offers it. Tasks 7, 8, 9 and 11 pin it.
- A closed ticket never offers a link; a closing ticket in a pull-request repository never offers Close ticket…, and in a direct one keeps it. Tasks 5, 9 and 10 pin it.
- A configured folder's add never sends a mode, remote or forge that differs from its configuration. Task 4 pins it.
- Every answer of a lifecycle request, resumed or resent, reaches the dialog, Activity and the lock, and a resend is sent as the command it was. Tasks 6b, 6c, 9, 11 and 13 pin it, through design Part K's outcomes, the end-to-end tests and the source scan.
- The automatic retirement still acts on `closed` and `promoted` only, `merged` and `unheld` reach only a confirmed cleanup, and no Clean up is offered that can only be refused or that would throw away an edit made since the poll. Tasks 11 and 12 pin it.
- Every new confirmed intent agrees with the library's prepare. Tasks 2, 9 and 11 pin it, through E-1.

---

## File Map And Dependency Order

All desktop paths are under `src/desktop/`.

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger | — |
| 1 | `model/repository_state/words.rs`, `model/repository_state/menu.rs`, `model/activity/copy.rs`, `model/activity/states/items.rs`, `view/sidebar.rs`, `services/requests.rs` (`label`, `label_in`), `view/operations/outcomes.rs`, `view/quit.rs`, `model/activity/requests.rs`, `model/activity/states.rs`, `model/operations/progress.rs` (the fallback), `model/publication.rs` (`classify_sync`, `SyncOutcome`), their tests; E-2 | 0 |
| 2 | `services/mod.rs` (`Backend::inspected`), `services/setup_poll.rs` (`Inspected`), `services/scheduler/registration.rs`, `services/scheduler/entity.rs` or `react.rs` (the call after a poll, the sequence), `services/scheduler/reconfigure.rs` (`scope_of`), `model/polling/state.rs` (`RepoSchedule`), `test_support/polling.rs`, a new `model/link_actions.rs`, `model/repository_state.rs` (`setup_pending`), `model/repository_state/menu.rs`, `view/workspace/repository_menu.rs`, `services/requests.rs` and `requests/build.rs` (`RepoSetupCancel`), `services/mod.rs` (`JobKind`), their tests; E-1 (setup cancel), E-5, E-5b, E-8, E-11 | 1 |
| 3 | `services/setup_poll.rs` (`Inspected.checkout`), `model/repository_state.rs` (`off_primary`, the setup row's sentence), `model/repository_state/words.rs`, their tests | 2 |
| 4 | `services/requests.rs` (`RepoEnable` fields), `requests/build.rs`, `view/add_repository.rs` and `add_repository/{share,submit,copy,checks}.rs`, `view/workspace/add_sheet.rs` (`add_ended` passes the code) and `add_sheet/share.rs`, `model/activity/requests.rs` (the refusals' words), `view/add_repository_tests/` (`vocabulary.rs`, `vocabulary_table.rs`, `keyboard.rs`), their tests; E-1 (`RepoEnable`), E-6, E-7 | 3 |
| 5 | `model/tickets.rs` (`Lifecycle::Closing`, `blocked_reasons`), `model/relations_edit.rs`, `model/relationships.rs`, `model/ticket_view.rs`, `view/item/sheet/fields.rs`, `view/item/pill.rs`, `view/item/details.rs`, `view/item/sheet/facts.rs`, `view/item/sheet.rs`, their tests | 4 |
| 6a | the ledger (the sweep and the tables) | 5 |
| 6b | `services/requests.rs` (`LifecycleVerb`, `lifecycle_verb`, `lifecycle_item`), `model/operations.rs`, `model/operations/lifecycle.rs`, every place 6a lists for LP1 and LP2, a new `lifecycle_places_tests.rs` beside `src/desktop/mod.rs`, their tests | 6a |
| 6c | `model/lifecycle_lock.rs` (the rows' verb, the lock's words by source), `view/item/lock.rs`, `view/drafts/row_actions.rs`, `view/workspace/activity.rs`, `model/operations/pending.rs` (`LifecycleRow.verb`), `model/activity/rows.rs` (`ResumeLifecycle`), `services/resends.rs`, `services/scheduler/reconfigure.rs` (`sharing`), their tests | 6b |
| 7 | `view/lifecycle.rs` (`Plan`, LP8's path), `view/lifecycle/{confirm,outcome,running}.rs`, `model/activity/lifecycle_lines.rs` (`StepKey`, `Reach::done`), `model/operations/progress.rs` (`stage_words`), `view/operations.rs` (`state_label`), `model/activity/intent_words.rs`, the dialog's tests; E-9, E-10 | 6c |
| 8 | `view/lifecycle/{stages,confirm,running,prepare,outcome,resumed}.rs` (titles, the Ask stage's lists, outcomes, the link box, the `setup_pending` words), `model/activity/lifecycle_lines.rs` (outcome lines), `view/item/header.rs` ("Approve…"), the dialog's tests | 7 |
| 9 | `services/requests.rs` and `requests/build.rs` (`TicketWithdrawClosure`), `services/mod.rs` (`JobKind`), `services/resends.rs` (its command), `view/item/header.rs` (Withdraw closure…), the dialog's withdraw path, their tests; E-1 (withdraw) | 8 |
| 10 | `view/item/header.rs` (the Pull request control), `view/item/sheet/facts.rs`, `view/item/details.rs` (`merged_at`), their tests | 9 |
| 11 | `services/requests.rs` and `requests/build.rs` (`ContextCleanup`), `services/mod.rs` (`JobKind`), `services/resends.rs` (its command), `view/lifecycle.rs` (`Plan::Cleanup`), the dialog's cleanup path, `view/item/header.rs` (Clean up…), their tests; E-1 (cleanup) | 10 |
| 12 | `model/polling/attempt.rs` (`cleanup`, `carries_targets`), `model/polling.rs` (`cleanup_offers`), `model/polling/entry.rs` (`text_of`), `model/activity/states/items.rs` (`cleanup_offer_rows`), `model/activity/copy/states.rs` (`disposition_sentence`), `view/activity/actions.rs`, their tests; E-3, E-4 | 11 |
| 13 | `model/operations/pending.rs` (`abandon_offered`), `model/activity/copy/states.rs`, `model/activity/states/pending.rs`, `view/operations/resume.rs`, their tests | 12 |
| 14 | `docs/RFC/desktop-information-architecture-and-editor.md`, `docs/RFC/pull-request-mode.md`, `docs/Cycles/wave-06-cycle-0{2,3,4,5}-*.md`, `skills/` and `.agents/skills/` (D-6) | 13 |
| 15 | — | 14 |

## Task 0: Baseline, References, Ledger

**Files:** create the ledger `docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-execution.md`.

- [ ] **Step 1:** In the worktree, `git fetch origin`, `git merge origin/main`, `git merge-base --is-ancestor origin/main HEAD`, `git status --short`. Record the base SHA and `HEAD` before and after in the ledger, and the follow-on ticket's ID (vh-5qq1g, `01M8M2Y06QV19AY13M601VD8B9`, filed at approval).
- [ ] **Step 2:** Re-check every name, path and line of design Baseline Facts 1 to 27 at the new `HEAD`, in a ledger table with its current file and line. A name that changed shape stops for the owner.
- [ ] **Step 3: Unverified.** Settle U-4 (name the accessor that gives an item pane its repository's summary) and U-8 (read how `services/worker.rs` and the credential flow handle a confirmed request's key, host and network stops, for the pull-request `RepoEnable`). Name the five poll and retirement commands `every_intent_builds_its_own_command` lacks (E-1). Record each answer.
- [ ] **Step 4: Premise sweep.** Grep the tests for `SHARE_MAIN`, `SHARE_MAIN_SET_UP`, `SHARE_MAIN_SHARES`, `MAIN_NAME`, `"Share main"`, `Lifecycle::Open`, `ClosureState::Closing`, `DependencyState::Closing`, `ClosingDependency`, `Disposition::Merged`, `Disposition::Unheld`, `up_to_date`, `carries_targets`, `Intent::RepoEnable {`, `pending_setup`, `publish_setup`, `Call::PendingSetup`, `stage_step`, `stage_words`, `steps_by_kind`, `dialog.plan`, `LifecycleRow`, `abandon_offered`, `ACTION_WORDS` and `"Approving and merging"` (U-6). Check each hit against E-1 to E-11 and E-5b; add each one beyond them as E-12 onwards. An edit that reverses an intent is listed for the owner before its task.
- [ ] **Step 5:** Confirm the module paths this plan names for its new tests (Tasks 1 to 13), and that no CI test list changes: this Cycle adds no test target.
- [ ] **Step 6:** Commit the ledger. The orchestrator publishes the branch and adds the start checkpoint comment.

## Task 1: The Primary's Name (Design Part A, R-1 To R-3; Acceptance A1)

**Files:** see the File Map. Named edit: E-2.

- [ ] **Step 1: Test first.** In `model/repository_state_tests/`, `primary_words_name_the_configured_primary`, one table: a summary with primary `development`, `main`, none with a first-time setup whose target is `trunk`, and none at all, in each mode, giving the menu item ("Share development", "Update development", "Share the primary branch", and with no remote "Share main…"), the sidebar's set-up item, the row's not-shared sentence and `SHARE_MAIN_SHARES`'s sentence. In `model/activity_tests/`, `activity_names_the_configured_primary`: the request row and outcome of a `RepoSync`, and the main Share button, in each case. In `model/publication_tests.rs`, `primary_has_local_commits_lists_the_commits`: a canned `PrimaryLocalCommitsDto` of two commits, complete and not, gives `SyncOutcome::PrimaryAhead` and Activity's words with no retry. Run each by exact name. Expected: FAIL.
- [ ] **Step 2: Implement** `PrimaryName`, `primary_words`, `repo_sync_words`, the sites of design Baseline Fact 3, `label_in` at the two callers of Baseline Fact 27, and `SyncOutcome::PrimaryAhead`.
- [ ] **Step 3: Apply E-2** (with `labels_are_fixed_text` and the `label` pins of Baseline Fact 27), then run each edited test by exact name. Expected: PASS, with the same text where the primary is `main`.
- [ ] **Step 4: Run** the three new tests. Expected: PASS. Static gates. **Commit** "desktop: name the configured primary".

## Task 2: A Pending Setup's Link And Cancel (Design Part C Items 1 To 4, LP7; R-7 To R-10, R-39, R-44; Acceptance A3)

**Files:** see the File Map. Named edits: E-1 (`RepoSetupCancel`), E-5, E-5b, E-8, E-11.

- [ ] **Step 1: Test first.** `desktop::model::link_actions::tests::link_actions_follow_the_url` (a URL gives Open pull request page and Copy link; none gives the sentence, as a disabled menu item, and Copy branch name). In `model/repository_state_tests/`, `a_pending_setup_offers_its_link_and_cancel`: a published first-time setup (state, sentence, menu with the link actions, Cancel setup… and Check now, without Share or Update), an unpublished one (its sentence and Cancel setup… only), a published and an unpublished change on a direct and a pull-request repository (the state kept, the sentence added, the items), each reading `Inspected` from the schedule, and a link whose setup ID differs from the list's not offered. In `services/`, `the_scheduler_keeps_the_setup_link`: with `PollingBackend`'s `Inspected` script (E-11), a registration read and an automatic poll's answer each store it on the schedule, an older read never replaces a newer one, and a failed read keeps the last value; after Cancel setup… the registration is read again (`scope_of`). Shell tests: `cancel_setup_submits_repo_setup_cancel` reads the submitted intent; `open_pull_request_page_opens_the_url` reads `cx.opened_url()`; `copy_link_copies_it` reads `cx.read_from_clipboard()`. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Backend::inspected` and `Inspected` (the setup's ID and link; `checkout` is Task 3's), its two calls and their sequence, `RepoSchedule`'s field, `scope_of`'s row, `LinkActions`, the row and menu, and `Intent::RepoSetupCancel` with `JobKind::RepoSetupCancel`, `confirmed`, `label`, `root`, `build` and every list of design Baseline Fact 2 that names each intent.
- [ ] **Step 3: Apply E-1** for `RepoSetupCancel`, **E-5**, **E-5b**, **E-8** and **E-11**. Run `confirmed_agrees_with_prepare_for_every_intent`, `every_intent_builds_its_own_command`, `changes_items_names_the_intents_that_can_change_items`, `syncs_comments_and_resume_stop_at_safe_points_and_saves_do_not`, `a_setup_pending_repository_reads_waiting_not_needs_fixing`, `menu_items_follow_the_state`, the `scope_of` tests E-5b changed and the consent tests E-8 changed, each by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: a pending setup's link and cancel".

## Task 3: The Checkout Warning (Design Part D, R-11, R-40; Acceptance A4)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `model/repository_state_tests/`, `the_row_warns_when_the_root_is_off_the_primary`: `Inspected.checkout` `NotOnPrimary` and `Dirty` give the state, label and sentence; none gives today's state; one row for each earlier state (Can't open, Needs fixing, Checking, Locked, Needs attention) wins over it; and a published first-time setup with a checkout problem keeps its state and gains the sentence. In `services/`, `the_scheduler_keeps_the_checkout_problem`: `PollingBackend` answering an inspection with `primary_not_checked_out`, and with `primary_dirty`. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `CheckoutProblem`, `Inspected.checkout` from `configuration.problems`, `off_primary` and the setup row's sentence.
- [ ] **Step 3: Run** the new tests and `each_state_and_its_precedence` by exact name. Expected: PASS. Static gates. **Commit** "desktop: warn when the root is off the primary".

## Task 4: Add Repository's Mode And Forge (Design Part B, R-4 To R-6, R-30, R-31, R-33, R-41; Acceptance A2)

**Files:** see the File Map. Named edits: E-1 (`RepoEnable`), E-6, E-7.

- [ ] **Step 1: Test first.** In `view/add_repository_tests/`: `the_mode_is_preset_by_the_remote`, one table over a GitHub, Bitbucket Cloud and GitLab SSH remote (By pull request), an unrecognised host (forge fields shown, Directly), the same with Kind chosen (By pull request), the mode chosen first and Kind after (the choice kept), a Web address with no Kind (no forge), and Keep on this computer (no choice). `a_configured_folder_shows_its_mode`: a configured direct folder with a GitHub remote (Directly, as text, no choice) and a configured pull-request folder (By pull request, as text, its remote fixed, no Keep), each sending `RepoEnable` with the three fields `None` and today's remote select. `a_pull_request_add_sends_one_enable`, with the job canned: one `RepoEnable` with the remote, `PullRequest` and the forge, and no `RemoteSelect`; with "Directly" chosen after a forge was entered, no forge. `a_direct_add_sends_todays_requests` (exempt as unchanged). `a_refused_pull_request_add_says_why`: canned `remote_primary_missing`, `primary_has_local_commits` and `remote_already_set_up` leave the sheet open with its notice's words and give Activity's row the same, with no repository added. For each stop U-8 found the worker handles, a row of what the sheet shows. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the three `RepoEnable` fields and their build, the sheet's configured and unconfigured states, the mode and forge controls and copy, `send_share`'s skip in pull-request mode, `add_ended`'s code for the sheet's notice, and the refusals' words.
- [ ] **Step 3: Apply E-1** for `RepoEnable`'s fields (with its two literals), **E-6** and **E-7**. Run `confirmed_agrees_with_prepare_for_every_intent`, `every_intent_builds_its_own_command`, `frame_copy_uses_the_vocabulary`, `add_and_create_by_keyboard` and `a_chosen_remote_is_selected_after_the_add_succeeds`, each by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: Add repository chooses how changes reach the primary".

## Task 5: The Closing State (Design Part E Items 1 And 2, R-12, R-15, R-34; Acceptance A5)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `model/tickets_tests.rs`, `a_closing_ticket_reads_closing`: one table over a ticket open, closing and closed giving `Lifecycle`, the list's Open, Closed and All membership and counts, and the marker. In `model/relationships_tests.rs`, `a_closing_dependency_reads_closing`: the related row's state and `blocked_reasons`' "Waits for closing ticket". A field-suggestion row that keeps a closing ticket. In `view/item/header_tests.rs`, `the_closing_ticket_s_pill_and_facts`: the pill words and the closure sentence for a closing ticket in each mode, and with publication pending, through `show_read`. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Lifecycle::Closing` and every arm of design Baseline Fact 10, and the words of Part E item 2.
- [ ] **Step 3: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: the closing state".

## Task 6a: The Lifecycle Plumbing's Checkpoint (Design Part K; R-32, R-46)

**Files:** the ledger.

- [ ] **Step 1:** Merge `origin/main` if it moved. Sweep `src/desktop/` for every pattern design Part K names, follow every helper found to its callers, and write each place into the ledger against the outcome of Part K it serves, with the existing tests that cover it. Re-read design Baseline Fact 24's stages from the library.
- [ ] **Step 2:** Write in the ledger the tables of Part K's outcomes (a row per place and verb), Part F item 3's lit steps and Part F item 7's outcomes, for every path, and the allow-list of files for the source scan.
- [ ] **Step 3:** A fresh reviewer (the most capable model) checks the sweep and the tables against the source. A place that fits no outcome stops for the owner. Commit the ledger; the orchestrator publishes the branch and posts the sweep and tables on the ticket.

## Task 6b: Lifecycle Answers And Places (Design Part K, LP1 And LP2; Acceptance A11)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** `desktop::model::operations::tests::lp1_every_lifecycle_answer_is_kept`: an answer of each data variant to its own request, to an `OperationResume` (with the item only in `scope.item_id`, and after a failed rows read) and to a resend, kept, telling the lock, its item found. `desktop::lifecycle_places_tests::lp2_every_place_knows_a_lifecycle`: a row per place 6a listed for LP2, fed a close and a promote (exempt as unchanged; the withdraw and cleanup rows come in Tasks 9 and 11). `desktop::lifecycle_places_tests::no_lifecycle_match_outside_the_ledger`: reads the desktop's sources and fails for a close-or-promote pattern in a file not on 6a's allow-list. Task 0 confirms the module paths. Run each by exact name. Expected: FAIL for LP1's pull-request rows and for the scan before its list exists.
- [ ] **Step 2: Implement** `LifecycleVerb` (`Close`, `Promote`), `Intent::lifecycle_verb` and `Intent::lifecycle_item`, LP1's keeping of answers and finding of items, and each LP2 place's use of them.
- [ ] **Step 3: Run** the new tests and the existing tests 6a listed for each place, each by exact name. Expected: PASS. Static gates. **Commit** "desktop: every lifecycle answer and place".

## Task 6c: Rows, Resends, Lock Words And The Shared Record (Design Part K, LP3, LP4 And LP9; R-14, R-25, R-42; Acceptance A11)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `model/operations_tests.rs`, `lp3_rows_carry_their_verb`: a row with each command and with none, giving the verb on the row, the lock's row and `ResumeLifecycle`. In `services/resends_tests.rs`, `lp3_a_resend_is_rebuilt_from_the_row_s_verb`: a close and a promote rebuilt as today, a Check now's row as today, and `a_resumes_answer_sends_the_named_request_or_nothing` unchanged (the withdraw and cleanup rows come in Tasks 9 and 11). In `model/lifecycle_lock_tests.rs`, `lp4_lock_words_follow_the_verb`: each source, verb and mode, the unknown verb, a stranded cleanup's row, and the words at the tab, the drafts row and the workspace's Activity. In `services/scheduler/reconfigure.rs`'s tests, `lp9_a_published_lifecycle_records_what_it_shared`: each data variant, its own request and a resume. Run each. Expected: FAIL for the rows that are new.
- [ ] **Step 2: Implement** `LifecycleVerb::Withdraw` and `Cleanup` (which the rows' commands give), the rows' verb, the resend's rebuild by verb, the lock's words from every source and at every place, and `sharing` by the answer's data.
- [ ] **Step 3: Run** the new tests and the existing tests 6a listed for these places, each by exact name. Expected: PASS. Static gates. **Commit** "desktop: lifecycle rows, resends and lock words by verb".

## Task 7: The Lifecycle Dialog I: Plan, Steps And Words (Design Part F Items 2 To 4, LP8; R-16, R-17, R-38, R-45; Acceptance A6)

**Files:** see the File Map. Named edits: E-9, E-10.

- [ ] **Step 1: Test first.** In `view/lifecycle/`, `pull_request_steps_light_in_order`: for the pull-request close, the new branch and the pull-request promote, the steps by plan and by `steps_by_kind`, the steps lit after each stage of Baseline Fact 24, never going back, and each step's done mark from a canned answer. `pull_request_stage_words`: the running words, `view/operations.rs`'s running label and Activity's request words for those paths. `lp8_a_run_without_its_preview_takes_its_path` (from the answer, the row's verb, the mode, and none known). `a_direct_close_keeps_its_steps` (exempt as unchanged). Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Plan` (without `Cleanup`), `StepKey::RecordClosure` and `ShareBranch` in their place with their done marks, `stage_step` by path, `steps_by_kind`'s verb and mode (the withdraw and cleanup arms give no steps until Tasks 9 and 11), LP8's path, and the words of Part F item 4.
- [ ] **Step 3: Apply E-9** and **E-10**. Run each edited test, the new tests, and the direct dialog tests Task 0 listed as reading `plan`, each by exact name. Expected: PASS. Static gates. **Commit** "desktop: the lifecycle dialog's pull-request steps".

## Task 8: The Lifecycle Dialog II: Titles, Outcomes And Links (Design Part F Items 5 To 8, Part C Item 5; R-18, R-19, R-27, R-35; Acceptance A6)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `view/lifecycle/`, `pull_request_outcomes`: one row per answer of Part F item 7 for the pull-request close, the new branch and the pull-request promote, each a canned preview and answer through `answer_next_prepare` and `answer_job`, giving the header, lines and link actions (with a URL and without), and the Ask stage's lists (the new branch's `unheld` and old copy); the same answers through a resumed dialog. `pull_request_titles`: the Ask, Running and Failed titles of those paths. `pull_request_failures`: a stale confirm (Prepare again), a blocked prepare, a replayed answer, a resumed run without its preview, and a promote's `remote_branch_deleted` offering Republish…. `setup_pending_has_its_own_words` for a prepare and a confirm of each verb that exists. In `view/item/header_tests.rs`, `approve_reads_approve_in_a_pull_request_repository`: `lifecycle_action` in each mode. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the titles, the Ask stage's lists, the outcome lines and the link box in the dialog and the resumed dialog, "Approve…", the Republish… way out, and the `setup_pending` words.
- [ ] **Step 3: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: the lifecycle dialog's pull-request outcomes".

## Task 9: Withdraw Closure… (Design Part E Item 3, Part F; R-13, R-34; Acceptances A5, A7, A11)

**Files:** see the File Map. Named edit: E-1 (`TicketWithdrawClosure`).

- [ ] **Step 1: Test first.** In `view/item/header_tests.rs`, `a_closing_ticket_offers_withdraw_by_mode`: in a pull-request repository a ticket open (Close ticket…), closing (Withdraw closure…) and closed (none); in a direct one a closing ticket keeps Close ticket… and has no Withdraw; Edit offered for a closing one in both. `withdraw_submits_ticket_withdraw_closure` (shell). `a_withdraw_end_to_end` (shell): submitted, answered, answered again to an `OperationResume`, and resent after a restart, reading the dialog, Activity, the lock words at every place they are shown and the item each time. The withdraw rows of Tasks 6b and 6c's tables (a resend rebuilt as a withdraw among them), the withdraw rows of E-1's `changes_items` test (LP10), and of `pull_request_steps_light_in_order`, `pull_request_stage_words`, `pull_request_outcomes` (`ok`, `already_applied`, `ticket_closed`), `pull_request_titles` and `setup_pending_has_its_own_words`, from the ledger's tables. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Intent::TicketWithdrawClosure` with its job kind and every list of design Baseline Fact 2, the resend's command, the header's action by mode and the dialog's withdraw path.
- [ ] **Step 3: Apply E-1** for withdraw. Run the four request tests of E-1 by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests and rows. Expected: PASS. Static gates. **Commit** "desktop: withdraw a closure".

## Task 10: The Item's Link And `merged_at` (Design Parts G And H, R-20, R-21; Acceptances A8, A9)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `view/item/header_tests.rs`, `the_header_offers_the_item_s_link`: through `show_read`, a ticket open with a link, closing with a link, and a document with and without a link, giving the control or none; Open and Copy read through `cx.opened_url()` and `cx.read_from_clipboard()`. `merged_at_is_shown_where_known`: a closed ticket and a document, each with and without `merged_at`, giving the facts' sentence and the details row. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the control and the two facts.
- [ ] **Step 3: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: the item's pull request link and when it reached the primary".

## Task 11: Clean Up: The Request, The Dialog And The Header (Design Part F's Cleanup, Part I Items 3 And 4, LP6's header part; R-23, R-24, R-36; Acceptances A10, A11)

**Files:** see the File Map. Named edit: E-1 (`ContextCleanup`).

- [ ] **Step 1: Test first.** In `view/item/header_tests.rs`, `the_header_offers_clean_up`: a closed ticket with an active context and no lifecycle row (offered); with a row with and without an operation ID, locked and not; after a rows read that failed; with a retirement of it offered or queued (none each); an open ticket (none); a document with `merged_at` and an active context (none). `clean_up_submits_context_cleanup` (shell). `a_cleanup_end_to_end` (shell): as for a withdraw, for a ticket's and a document's cleanup. The cleanup rows of Tasks 6b and 6c's tables (a resend rebuilt as a cleanup among them), the cleanup rows of E-1's `changes_items` test (LP10), and of `pull_request_steps_light_in_order`, `pull_request_stage_words`, `pull_request_outcomes` (`ok` for each `remote_branch`, each `pending` value, `external_change`, `not_done_on_primary`, `context_behind_remote`), `pull_request_titles` and `setup_pending_has_its_own_words`, from the ledger's tables. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Intent::ContextCleanup` with its job kind and every list of design Baseline Fact 2, the resend's command, `Plan::Cleanup`, the cleanup's step and words, the header's action and the dialog's cleanup path.
- [ ] **Step 3: Apply E-1** for cleanup. Run the four request tests of E-1 by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests and rows. Expected: PASS. Static gates. **Commit** "desktop: clean up a merged item's context".

## Task 12: Clean Up Offers (Design Part I Items 1 And 2, LP6; R-22, R-43; Acceptance A10)

**Files:** see the File Map. Named edits: E-3, E-4.

- [ ] **Step 1: Test first.** In `model/polling_schedule_tests.rs`, `cleanup_targets_are_summarized`: `Merged` and `Unheld` from a completed attempt enter `cleanup` and `carries_targets`, from another attempt count as up to date, and `retire` is unchanged. In `model/polling_tests.rs`, `cleanup_offers_follow_the_last_attempt`. In `model/activity_tests/`, `cleanup_offers_leave_out_what_lp6_names` (a lifecycle row listed, a failed rows read, a cleanup or retirement request since the attempt, a save, checkpoint or comment heard since, a retirement offered or queued) and `cleanup_offer_words` (each disposition's title, sentence and button). A shell test, `clean_up_from_activity_opens_the_dialog`. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `AttemptSummary.cleanup`, `carries_targets`, `cleanup_offers`, `cleanup_offer_rows` with LP6's filter and their action, and the two sentences.
- [ ] **Step 3: Apply E-3** and **E-4**. Run each edited test by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: offer to clean up a merged item".

## Task 13: Operations: Words, Resume And Abandon (Design Part J, LP5, LP11; R-26, R-37; Acceptance A11)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `model/operations_tests.rs`, `lifecycle_rows_say_their_verb_and_offer_its_actions`: a `Close` row with command `ticket close`, `ticket withdraw-closure`, `context cleanup` and none, and a `Promote` row with `context cleanup`, in each mode, giving the row's words and the offers: Resume where `next_action` is Resume; Abandon… for a cleanup with an operation ID that this process has not queued or running, at `confirmed`, at `remote_deleting` and at `abandoned` when stranded, and not from `remote_deleted` on, not while queued or running here, and for no other row; a stranded cleanup's words. A shell test, `resume_opens_the_verb_s_dialog`, reads the dialog's intent after Resume of a withdraw and a cleanup row. `a_new_branch_record_at_confirmed_stays_unlocked` (exempt as unchanged, R-26). Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the rows' words, Resume's routing, and `abandon_offered`'s cleanup case.
- [ ] **Step 3: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: lifecycle rows by their command".

## Task 14: The Document And Skill Amendments (Design D-1 To D-4, D-6)

**Files:** `docs/RFC/desktop-information-architecture-and-editor.md` (D-1), `docs/RFC/pull-request-mode.md` (D-2), `docs/Cycles/wave-06-cycle-04-pull-request-promote.md` (D-3), `docs/Cycles/wave-06-cycle-05-after-the-merge.md`, `wave-06-cycle-02-pull-request-onboarding.md` and `wave-06-cycle-03-pull-request-close.md` (D-4), and the skills of D-6 in `skills/` and `.agents/skills/`. As Cycles 01 to 05 did, they are edited on the ticket branch with Git and merge with the ticket, one line per paragraph.

- [ ] **Step 1:** Write D-1 to D-4 and D-6, each amendment dated and naming vh-p7st2; D-2 and D-3 name the follow-on ticket vh-5qq1g.
- [ ] **Step 2: Check the links** the amendments add: for each relative link, its target exists from the document's directory (for example `test -e docs/RFC/<target>`); record it in the ledger. Expected: every target exists.
- [ ] **Step 3: Run**, each by exact name in `--test cli` (module `skills`): `skills_are_well_formed`, `skill_links_stay_inside_the_set_and_resolve` and `skill_commands_are_catalogued`, and the test that keeps `.agents/skills/` equal to `skills/`, which Task 0 names. Expected: PASS.
- [ ] **Step 4: Commit** "docs: the desktop for pull-request mode".

## Task 15: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved. Then `git merge-tree --write-tree HEAD origin/main`. Expected: no conflicts.
- [ ] **Step 2:** The static gates. Expected: clean.
- [ ] **Step 3: The fast tier**, AGENTS.md's command as written, with `--no-fail-fast`. Expected: PASS, apart from the known desktop-scheduler load flakes, each then passed alone. Record the time (Cycle 05: 6411 s, `--bin manyhands` 1831 s). `git diff --name-only origin/main...HEAD` must show no path of AGENTS.md's SSH table, so no SSH-tier target runs.
- [ ] **Step 4: Final review.** A fresh reviewer (the most capable model) reviews the whole branch against the design; a fix wave follows if needed, and after it only the targets whose code or tests changed run again.
- [ ] **Step 5:** Update the Cycle document's Acceptance statuses (through `manyhands-documents`) and the ledger. The orchestrator adds the review-ready comment (gates, tier and time, the named edits applied, the owner's on-screen check if one was asked for) and publishes the branch.
- [ ] **Step 6: After review approval only:** commit any owned edit to the ticket's `ticket.md`, save the status as done with `ticket save`, publish with `item sync`, then run `ticket close --prepare` from the main checkout with the key loaded in ssh-agent, show the owner what will merge, publish and be removed, and `--confirm` after the owner's go-ahead. The close performs the merge. Then, with the owner's go-ahead: D-5 through `manyhands-documents` (tick Cycle 06's and vh-fk279's boxes in the Wave 06 document, save, publish and promote it; set this Cycle's three documents' status to done; promote the three). vh-fk279 was closed at approval as superseded (Cycle document decision 8), so only its Wave 06 entry remains. Native CI runs after the merge, on main, only when the owner dispatches it.

## Plan Self-Review

| Acceptance or ruling | Task |
| --- | --- |
| A1 | 1 |
| A2 | 4 |
| A3 | 2, 8 (the `setup_pending` words) |
| A4 | 3 |
| A5 | 5, 9 (the header) |
| A6 | 7, 8 |
| A7 | 9 |
| A8 | 2 (`LinkActions`), 10 |
| A9 | 10 |
| A10 | 11, 12 |
| A11 | 6a, 6b, 6c, 9, 11, 13 |
| A12 | 2, 4, 9, 11 (E-1), 15 |
| R-1, R-2, R-3 | 1 |
| R-4, R-5, R-6, R-30, R-31, R-33, R-41 | 4 |
| R-7, R-8, R-9, R-10, R-28, R-39, R-44 | 2 |
| R-11, R-40 | 3 |
| R-12, R-15 | 5 |
| R-32, R-46 | 6a, 6b |
| R-14, R-25, R-42 | 6c |
| R-16, R-17, R-38, R-45 | 7 |
| R-18, R-19, R-27, R-35 | 8 |
| R-13 | 9 |
| R-34 | 5, 9 |
| R-20, R-21 | 10 |
| R-23, R-24, R-36 | 11 |
| R-22, R-43 | 12 |
| R-26, R-37 | 13 |
| R-29 | 2, 4, 6b to 11 |
| Review Focus lines | 1, 4 to 13 |

Checked: every design Part has a task (A: 1; B: 4; C: 2, 3 and 8; D: 3; E: 5, 6 and 9; F: 7, 8, 9 and 11; G and H: 10; I: 11 and 12; J: 13; K: 6a, 6b and 6c, with LP8 in 7, its withdraw and cleanup rows and end-to-end tests in 9 and 11, LP5 and LP11 in 13, LP6 in 11 and 12, LP7 in 2, LP10 in E-1's rows); every field, variant and intent is added in the task that first uses it (`Inspected.checkout` in Task 3; the three intents in Tasks 2, 9 and 11; `Lifecycle::Closing` in Task 5; `LifecycleVerb` in Task 6b with `Close` and `Promote` and in 6c with the two values the rows' commands give; `Plan` and the two `StepKey`s in Task 7, with `Plan::Cleanup` in Task 11); every test row that names an intent lands with it; the interfaces named across tasks agree (`PrimaryName`, `primary_words`, `repo_sync_words`, `Inspected`, `LinkActions`, `CheckoutProblem`, `LifecycleVerb`, `lifecycle_verb`, `Plan`, `cleanup_offers`); no placeholder steps; no test target is added, so no CI list changes.
