---
id: 01M8KMM5MEX59762M3RSZWQYV9
title: 'Wave 06 Cycle 06 Implementation Plan: Desktop For Pull-Request Mode'
manyhands_managed: true
manyhands_kind: document
---
# Wave 06 Cycle 06 Implementation Plan: Desktop For Pull-Request Mode

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the desktop pull-request mode: the configured primary's name everywhere, Add repository's mode and forge, a pending setup's link and cancellation, the checkout warning, the closing state and Withdraw, the pull-request close, promote and cleanup in the lifecycle dialog with their links, the item's link, `merged_at`, Clean up offers, and lifecycle rows named by their command.

**Architecture:** Desktop-only (`src/desktop/`), using library calls that are public on main. The scheduler keeps what its existing `inspect_repository` call gives (the setup link and the checkout problems) on the repository's schedule, where the row reads it (design Parts C and D). The lifecycle dialog holds a `Plan` enum of the four preview shapes and takes its steps and outcome from it (Part F). Three new confirmed intents, `RepoSetupCancel`, `TicketWithdrawClosure` and `ContextCleanup`, join the existing request plumbing. One `LinkActions` model serves every link.

**Tech Stack:** Rust, GPUI through `gpui_kit::*`, the desktop's test shell and canned backends.

**Spec:** [Cycle 06 design](2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-design.md) (revision 1), under the [Cycle document](../Cycles/wave-06-cycle-06-desktop-for-pull-request-mode.md) and the [Pull-Request Mode RFC](../RFC/pull-request-mode.md).

Status: **draft**, revision 1, 2026-11-29. Not yet independently reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents, approved the named test edits, authorized implementation and chosen the execution method. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M87685PKX0TF007VW1MB1RGJ` on `manyhands/ticket/01M87685PKX0TF007VW1MB1RGJ`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session). Desktop compile checks run as `devenv shell -- cargo check --locked --features desktop-test-support --tests`, on their own.

**Registry.** Never run this branch's desktop or CLI against the owner's registry. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`.

**Scope.** No file outside `src/desktop/` changes in Tasks 1 to 10, apart from the ledger. No library, CLI, schema or golden change. A step that seems to need one stops for the owner.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --locked --features desktop-test-support --bin manyhands <module path>::<test> -- --exact`. Cargo takes one filter per run, so each test is its own run. Task 0 confirms every module path this plan names, and the ledger records any correction.
- Every run must report more than zero tests run. A run of zero is a failed step: a module of helpers only matches nothing.
- New test files are declared as `#[cfg(all(test, feature = "desktop-test-support"))] #[path = "…_tests.rs"] mod tests;` beside the module they test, or as a submodule of an existing tests module.
- Each new test sits at the cheapest layer: a model table with no window first; a shell test only for submission, enablement, the dialog's stages and the link's effects (design, Testing). Variations go in one table per function.
- No appearance tests: nothing asserts icons, colours, widths, layout or that a view renders. Focus is read after at least one draw; guards are driven by dispatched actions, never pointer clicks.
- No real waits: canned answers never answer `busy` unless a row asks for it with a held clock.
- The fast tier runs once, in Task 12, with `--no-fail-fast`; after a fix wave, only the targets whose code or tests changed run again. No SSH-tier target runs: the Cycle is desktop-only (AGENTS.md, "Desktop-only and drafts changes").

**Every new check fails first.** Each new test or assertion is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger. A table's rows are each shown red, by one run per stub. A row that pins unchanged direct behaviour is exempt, and recorded as such.

**Test edits.** The design's named edits E-1 to E-8, and the edits Task 0's sweep finds, under the owner's test-edit approval: each logged in the ledger as E-9 onwards with its reason. An edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates: a function, field or variant is added in the task that first uses it from production code (a field with no reader fails `clippy -D warnings`), an enum's exhaustive matches get their arms in the task that adds the value, and a new intent lands with its `every_intent` row (E-1).

**Code rules.** GPUI only through `gpui_kit::*`, never a glob import. New copy lives in the module's copy file or `model/activity/copy.rs`, never inline; Add repository's copy in `view/add_repository/copy.rs` and its vocabulary table, with "share" for "publish" (design R-30).

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Tasks 6 and 12, and whenever main moves. Never rebase.

**Publish.** After each task's commit, the orchestrator publishes the branch with `item sync` from the main checkout and checks that `HEAD` equals `origin/manyhands/ticket/01M87685PKX0TF007VW1MB1RGJ`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 12, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Ticket checkpoints.** The orchestrator adds a comment to vh-p7st2 after Tasks 0, 4, 6 (the design checkpoint's record, before any code of Part F), 9 and at review-ready. Each covers every task since the last one: its commits, the tests that ran, the checkpoints and the edits applied. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M87685PKX0TF007VW1MB1RGJ --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- Direct mode is unchanged: the same requests (a direct add's two requests, the direct close's and promote's), the same steps and outcome lines, and the same words but the primary's name. Tasks 1, 4 and 6 pin it.
- No pull-request path shows a merge into the primary or a sharing of it, and every one that gives a link offers it. Tasks 6, 7 and 9 pin it.
- A closed ticket never offers a link; a closing ticket never offers Close ticket…. Tasks 5, 7 and 8 pin it.
- The automatic retirement still acts on `closed` and `promoted` only, and `merged` and `unheld` reach only a confirmed cleanup. Task 9 pins it.
- Every new confirmed intent agrees with the library's prepare. Tasks 2, 7 and 9 pin it, through E-1.

---

## File Map And Dependency Order

| Task | Files | Depends on |
| --- | --- | --- |
| 0 | the ledger | — |
| 1 | `model/repository_state/words.rs`, `model/repository_state/menu.rs`, `model/activity/copy.rs`, `view/sidebar.rs`, `services/requests.rs` (`label`), `model/activity/requests.rs`, `model/activity/states.rs`, `model/operations/progress.rs`, `model/publication.rs` (`classify_sync`, `SyncOutcome`), their tests; E-2 | 0 |
| 2 | `services/mod.rs` (`Backend::inspected`), `services/setup_poll.rs`, `services/scheduler/registration.rs`, `services/poll.rs`, `model/polling.rs` (`RepoSchedule`), `test_support/delaying.rs` and `polling.rs` (the trait's doubles), a new `model/link_actions.rs`, `model/repository_state.rs` (`setup_pending`), `model/repository_state/menu.rs`, `view/workspace/repository_menu.rs`, `services/requests.rs` and `requests/build.rs` (`RepoSetupCancel`), `services/mod.rs` (`JobKind`), their tests; E-1 (setup cancel), E-5 | 1 |
| 3 | `services/setup_poll.rs` (`Inspected.checkout`), `model/repository_state.rs` (`off_primary`), `model/repository_state/words.rs`, their tests | 2 |
| 4 | `services/requests.rs` (`RepoEnable` fields), `requests/build.rs`, `view/add_repository.rs` and `add_repository/{share,submit,copy}.rs`, `view/workspace/add_sheet/share.rs`, `view/confirm.rs` (the answer's link), `add_repository_tests/` (`vocabulary.rs` table rows), their tests; E-1 (`RepoEnable`) | 3 |
| 5 | `model/tickets.rs` (`Lifecycle::Closing`, `blocked_reasons`), `model/relations_edit.rs`, `model/relationships.rs`, `model/ticket_view.rs`, `view/item/pill.rs`, `view/item/details.rs`, `view/item/sheet/facts.rs`, `view/item/sheet.rs`, `view/item/lock.rs` (`CLOSING`), their tests; E-6 (lock words) | 4 |
| 6 | `view/lifecycle.rs` (`Plan`), `view/lifecycle/{confirm,outcome,running,stages,prepare}.rs`, `model/activity/lifecycle_lines.rs` (`StepKey`, outcome lines), `view/item/header.rs` (`lifecycle_action`'s "Approve…"), the dialog's tests | 5 |
| 7 | `services/requests.rs` and `requests/build.rs` (`TicketWithdrawClosure`), `services/mod.rs` (`JobKind`), `view/item/header.rs` (Withdraw closure…), the dialog's withdraw path, the request plumbing lists of design Baseline Fact 2, their tests; E-1 (withdraw) | 6 |
| 8 | `view/item/header.rs` (the Pull request control), `view/item/sheet/facts.rs`, `view/item/details.rs` (`merged_at`), their tests | 7 |
| 9 | `model/polling/attempt.rs` (`cleanup`), `model/polling.rs` (`cleanup_offers`), `model/activity/states/items.rs` (`cleanup_offer_rows`), `model/activity/copy/states.rs`, `services/requests.rs` and `requests/build.rs` (`ContextCleanup`), `services/mod.rs` (`JobKind`), `view/item/header.rs` (Clean up…), the dialog's cleanup path, `view/activity/actions.rs`, their tests; E-1 (cleanup), E-3, E-4 | 8 |
| 10 | `model/operations/pending.rs` (`LifecycleRow.verb`, `abandon_offered`), `model/lifecycle_lock.rs` (the row's verb), `view/item/lock.rs` (words by verb), `model/activity/copy/states.rs`, `model/activity/states/pending.rs`, `view/operations/resume.rs`, their tests; E-6 | 9 |
| 11 | `docs/RFC/desktop-information-architecture-and-editor.md`, `docs/RFC/pull-request-mode.md`, `docs/Cycles/wave-06-cycle-04-pull-request-promote.md`, `docs/Cycles/wave-06-cycle-05-after-the-merge.md` | 10 |
| 12 | — | 11 |

All desktop paths are under `src/desktop/`.

## Task 0: Baseline, References, Ledger

**Files:** create the ledger `docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-execution.md`.

- [ ] **Step 1:** In the worktree, `git fetch origin`, `git merge origin/main`, `git merge-base --is-ancestor origin/main HEAD`, `git status --short`. Record the base SHA and `HEAD` before and after in the ledger.
- [ ] **Step 2:** Re-check every name, path and line of design Baseline Facts 1 to 21 at the new `HEAD`, in a ledger table with its current file and line. A name that changed shape stops for the owner.
- [ ] **Step 3: Unverified.** Settle U-2 (read `src/results.rs` `redact_url` and `src/forge.rs` `parse`), U-3 (read `read/status.rs` for a withdraw record's attribution), U-4 (name the accessor that gives an item pane its repository's summary), U-5 (read `view/confirm.rs`'s answered phase), U-7 (read how the test doubles answer `pending_setup`) and the library's cancellation list for the two new lifecycle intents (design Part F item 1). Record each answer. U-1 is Task 6's.
- [ ] **Step 4: Premise sweep.** Grep the tests for `SHARE_MAIN`, `SHARE_MAIN_SET_UP`, `SHARE_MAIN_SHARES`, `MAIN_NAME`, `"Share main"`, `"Closing\u{2026}"`, `CLOSING`, `Lifecycle::Open`, `ClosureState::Closing`, `DependencyState::Closing`, `ClosingDependency`, `Disposition::Merged`, `Disposition::Unheld`, `up_to_date`, `Intent::RepoEnable {`, `UNLOCKED_STEPS`, `steps_by_kind`, `LifecycleRow`, `abandon_offered` and `ACTION_WORDS`. List every test each edit of E-1 to E-8 touches, with its fixture's primary for E-2 (U-6). Add each hit beyond them as E-9 onwards. An edit that reverses an intent is listed for the owner before its task.
- [ ] **Step 5:** Confirm the module paths this plan names for its new tests (Tasks 1 to 10), and that no CI test list changes: this Cycle adds no test target.
- [ ] **Step 6:** Commit the ledger. The orchestrator publishes the branch and adds the start checkpoint comment.

## Task 1: The Primary's Name (Design Part A, R-1 To R-3; Acceptance A1)

**Files:** see the File Map. Named edit: E-2.

- [ ] **Step 1: Test first.** In `model/repository_state_tests/` add `primary_words_name_the_configured_primary`, one table: a summary with primary `development`, `main`, none with a first-time setup whose target is `trunk`, and none at all, in each mode, giving the menu item ("Share development", "Update development", "Share the primary branch", "Share main…" with no remote), the row's not-shared sentence and `SHARE_MAIN_SHARES`'s sentence. In `model/activity_tests/` add `activity_names_the_configured_primary` for the request row and outcome of a `RepoSync` in each case. In `model/publication_tests.rs` add `primary_has_local_commits_lists_the_commits`: a canned `PrimaryLocalCommitsDto` of two commits, complete and not, gives `SyncOutcome::PrimaryAhead` and Activity's words with no retry. Run each by exact name. Expected: FAIL.
- [ ] **Step 2: Implement** `PrimaryName`, `primary_words`, `repo_sync_words`, the sites of design Baseline Fact 3, and `SyncOutcome::PrimaryAhead`.
- [ ] **Step 3: Apply E-2** as Task 0 listed it, then run each edited test by exact name. Expected: PASS, with the same text where the primary is `main`.
- [ ] **Step 4: Run** the three new tests. Expected: PASS. Static gates. **Commit** "desktop: name the configured primary".

## Task 2: A Pending Setup's Link And Cancel (Design Part C Items 1 To 4, R-7 To R-10; Acceptance A3)

**Files:** see the File Map. Named edits: E-1 (`RepoSetupCancel`), E-5.

- [ ] **Step 1: Test first.** `model::link_actions::tests::link_actions_follow_the_url` (a URL gives Open and Copy link; none gives the sentence and Copy branch name). In `model/repository_state_tests/`, `a_pending_setup_offers_its_link_and_cancel`: a published first-time setup (state, sentence, menu with Open, Copy, Cancel, without Share or Update), an unpublished one (Cancel only), a published change on a direct and a pull-request repository (the state kept, the sentence added, the three items), each reading `Inspected` from the schedule. In `services/` a scheduler test, `the_registration_read_keeps_the_setup_link`, with `PollingBackend`'s inspection answer. A shell test, `cancel_setup_submits_repo_setup_cancel`, reads the submitted intent; and `open_pull_request_page_opens_the_url` reads `cx.opened_url()` and `copy_link_copies_it` `cx.read_from_clipboard()`. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Backend::inspected` and `Inspected` (link and setup kind; `checkout` is Task 3's), the doubles in `test_support/`, `RepoSchedule`'s fields, `LinkActions`, the row and menu, and `Intent::RepoSetupCancel` with `JobKind::RepoSetupCancel`, `confirmed`, `label`, `root`, `build` and every list of design Baseline Fact 2 that names each intent.
- [ ] **Step 3: Apply E-1** for `RepoSetupCancel` and **E-5**. Run `confirmed_agrees_with_prepare_for_every_intent`, `every_intent_builds_its_own_command`, `a_setup_pending_repository_reads_waiting_not_needs_fixing` and the menu table test by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: a pending setup's link and cancel".

## Task 3: The Checkout Warning (Design Part D, R-11; Acceptance A4)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** In `model/repository_state_tests/`, `the_row_warns_when_the_root_is_off_the_primary`: `Inspected.checkout` `NotOnPrimary` and `Dirty` give the state, label and sentence; none gives today's state; and one row for each earlier state (Can't open, a pending setup, Needs fixing, Checking, Locked, Needs attention) wins over it. In `services/`, `the_poll_keeps_the_checkout_problem`, with `PollingBackend` answering an inspection with `primary_not_checked_out`. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `CheckoutProblem`, `Inspected.checkout` from `configuration.problems`, and `off_primary`.
- [ ] **Step 3: Run** the new tests and `each_state_and_its_precedence` by exact name. Expected: PASS. Static gates. **Commit** "desktop: warn when the root is off the primary".

## Task 4: Add Repository's Mode And Forge (Design Part B, R-4 To R-6, R-30; Acceptance A2)

**Files:** see the File Map. Named edits: E-1 (`RepoEnable`), E-7, E-8.

- [ ] **Step 1: Test first.** In `view/add_repository_tests/`, `the_mode_is_preset_by_the_remote`: one table over a GitHub, Bitbucket Cloud and GitLab SSH remote (By pull request), an unrecognised host (forge fields shown, Directly), the same with Kind chosen (By pull request), with the mode chosen first and Kind after (the choice kept), and Keep on this computer (no choice). `a_pull_request_add_sends_one_enable` reads the submitted intents: one `RepoEnable` with the remote, `PullRequest` and the forge, and no `RemoteSelect`; `a_direct_add_sends_todays_requests` (exempt as unchanged): `RepoEnable` with the three fields `None`, then `RemoteSelect`. `the_add_answer_offers_the_setup_link`: a canned `SetupMutationDto` answer shows the link actions (U-5). Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the three `RepoEnable` fields and their build, the sheet's mode and forge state, its controls and copy, `send_share`'s skip in pull-request mode, and the answered phase's link.
- [ ] **Step 3: Apply E-1** for `RepoEnable`'s fields, **E-7** (the vocabulary table's new words) and **E-8** (the new controls' focus rows, read after a draw, by dispatched actions). Run `confirmed_agrees_with_prepare_for_every_intent`, `every_intent_builds_its_own_command`, `frame_copy_uses_the_vocabulary` and `add_and_create_by_keyboard` by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests and the Add tests whose names Task 0 listed for the submitted intents (`a_chosen_remote_is_selected_after_the_add_succeeds` among them), each by exact name. Expected: PASS. Static gates. **Commit** "desktop: Add repository chooses how changes reach the primary".

## Task 5: The Closing State (Design Part E Items 1, 2 And 4, R-12, R-14, R-15; Acceptance A5)

**Files:** see the File Map. Named edit: E-6 (the lock's words).

- [ ] **Step 1: Test first.** In `model/tickets_tests.rs`, `a_closing_ticket_reads_closing`: one table over a ticket open, closing and closed giving `Lifecycle`, the list's Open, Closed and All membership and counts, and the marker. In `model/relationships_tests.rs` (or its existing tests module), `a_closing_dependency_reads_closing`: the related row's state and `blocked_reasons`' "Waits for closing ticket". In `view/item/`, `the_closing_ticket_s_pill_and_facts`: the pill words and the closure sentence for a closing ticket, through `show_read`. `an_unfinished_close_reads_closing_ticket` for the lock words. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Lifecycle::Closing` and every arm of design Baseline Fact 10, the words of Part E item 2, and `CLOSING`'s new words.
- [ ] **Step 3: Apply E-6** as Task 0 listed it. Run each edited test by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: the closing state".

## Task 6: The Lifecycle Dialog's Pull-Request Paths (Design Part F Items 2 To 7, Part C Item 5; R-16 To R-19, R-27; Acceptance A6)

**Files:** see the File Map.

- [ ] **Step 1: Design checkpoint, before any code.** Merge `origin/main` if it moved. Read the progress stages each pull-request path and the cleanup emit, in order (U-1: `mutation/progress.rs`, the closure and promotion runners' events, `closure/new_branch.rs`, the withdraw lifecycle and the cleanup path), and write them in the ledger. Write the lit-step table and the outcome table for every path in the ledger. Then write, as failing tests in `view/lifecycle/`, `pull_request_steps_light_in_order` (one row per path that exists in this task, the pull-request close, the new branch and the pull-request promote: its stage sequence and the steps lit after each stage, never going back) and `pull_request_outcomes` (one row per answer of Part F item 5 for those paths, a canned preview and answer through `answer_next_prepare` and `answer_job`: header, lines and link actions). The withdraw rows are added in Task 7 and the cleanup rows in Task 9, from the ledger's tables, because their intents do not exist yet. A fresh reviewer checks the tables against the library; the orchestrator posts them on the ticket. A sequence that cannot be lit without going back, or an answer no row fits, stops for the owner.
- [ ] **Step 2: Test first, the rest.** `a_direct_close_keeps_its_steps` (exempt as unchanged: the direct plan's steps and outcome are today's). `approve_reads_approve_in_a_pull_request_repository`: `lifecycle_action` and the dialog's title, running and failed words in each mode. `setup_pending_has_its_own_words` for a prepare and a confirm answered `setup_pending`. Run each. Expected: FAIL.
- [ ] **Step 3: Implement** `Plan` (without `Cleanup`), `LifecycleVerb` (`Close` and `Promote`), the steps table, `StepKey::NewBranch`, `RecordClosure` and `ShareBranch` and their lighting, the Ask stage's lists, the outcome table and its link box, "Approve…", and the `setup_pending` words. The close-through-a-new-branch path is the close verb's `new_branch` preview.
- [ ] **Step 4: Run** the Step 1 and Step 2 tests, and the dialog tests Task 0 listed as reading `plan`, each by exact name. Expected: PASS. Static gates. **Commit** "desktop: the lifecycle dialog's pull-request paths".

## Task 7: Withdraw Closure… (Design Part E Item 3, Part F Item 1; R-13; Acceptances A5, A7)

**Files:** see the File Map. Named edit: E-1 (`TicketWithdrawClosure`).

- [ ] **Step 1: Test first.** `a_closing_ticket_offers_withdraw`: `lifecycle_action` for a ticket open (Close ticket…), closing (Withdraw closure…) and closed (none), with Edit offered for the closing one. `withdraw_submits_ticket_withdraw_closure` (shell). The withdraw rows of `pull_request_steps_light_in_order` and `pull_request_outcomes`, from the ledger's tables of Task 6's checkpoint. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `Intent::TicketWithdrawClosure` with its job kind and every list of design Baseline Fact 2, `LifecycleVerb::Withdraw`, `StepKey::Withdraw`, the header's action and the dialog's withdraw path.
- [ ] **Step 3: Apply E-1** for withdraw. Run `confirmed_agrees_with_prepare_for_every_intent` and `every_intent_builds_its_own_command`. Expected: PASS.
- [ ] **Step 4: Run** the new tests and rows. Expected: PASS. Static gates. **Commit** "desktop: withdraw a closure".

## Task 8: The Item's Link And `merged_at` (Design Parts G And H, R-20, R-21; Acceptances A8, A9)

**Files:** see the File Map.

- [ ] **Step 1: Test first.** `the_header_offers_the_item_s_link`: through `show_read`, a ticket open with a link, closing with a link, closed (null), and a document with and without a link, giving the control or none; Open and Copy read through `cx.opened_url()` and `cx.read_from_clipboard()`. `merged_at_is_shown_where_known`: a closed ticket and a document, each with and without `merged_at`, giving the facts' sentence and the details row. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the control and the two facts.
- [ ] **Step 3: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: the item's pull request link and when it reached the primary".

## Task 9: Clean Up (Design Part I, Part F's Cleanup Path; R-22 To R-24; Acceptance A10)

**Files:** see the File Map. Named edits: E-1 (`ContextCleanup`), E-3, E-4.

- [ ] **Step 1: Test first.** `cleanup_targets_are_summarized` (in `model/polling_schedule_tests.rs`): `Merged` and `Unheld` from a completed attempt enter `cleanup`, from another attempt do not, and `retire` is unchanged. `cleanup_offers_follow_the_last_attempt` (in `model/polling_tests` or its existing tests module): the offers, less one whose cleanup is queued. `cleanup_offer_words` (in `model/activity_tests/`): each disposition's title and button. `the_header_offers_clean_up` (through `show_read`): a closed ticket with an active context, unlocked and locked; an open ticket; and a document with `merged_at` and an active context (none, R-23). `clean_up_submits_context_cleanup` (shell). The cleanup rows of `pull_request_steps_light_in_order` and `pull_request_outcomes`, from the ledger's tables. Run each. Expected: FAIL.
- [ ] **Step 2: Implement** `AttemptSummary.cleanup`, `cleanup_offers`, `cleanup_offer_rows` and their action, `Intent::ContextCleanup` with its job kind and every list of design Baseline Fact 2, `LifecycleVerb::Cleanup`, `Plan::Cleanup`, `StepKey::DeleteRemote`, the header's action and the dialog's cleanup path.
- [ ] **Step 3: Apply E-1** for cleanup, **E-3** and **E-4**. Run each edited test by exact name, and `confirmed_agrees_with_prepare_for_every_intent` and `every_intent_builds_its_own_command`. Expected: PASS.
- [ ] **Step 4: Run** the new tests and rows. Expected: PASS. Static gates. **Commit** "desktop: clean up a merged item's context".

## Task 10: Operations By Verb (Design Part J, Part E Item 4; R-14, R-25, R-26; Acceptance A11)

**Files:** see the File Map. Named edit: E-6 (the lock's rows).

- [ ] **Step 1: Test first.** In `model/operations_tests.rs`, `lifecycle_rows_carry_their_verb`: a `Close` row with command `ticket close`, `ticket withdraw-closure`, `context cleanup` and none, and a `Promote` row with `context cleanup`, giving the verb, the row's words and the offers (Resume for each; Abandon… for a cleanup with an operation ID only). In `model/lifecycle_lock_tests.rs`, `lock_words_follow_the_verb`. A shell test, `resume_opens_the_verb_s_dialog`, reads the dialog's intent after Resume of a cleanup row. `a_new_branch_record_at_confirmed_stays_unlocked` (exempt as unchanged, R-26). Run each. Expected: FAIL.
- [ ] **Step 2: Implement** the verb on both rows, the words, Resume's routing, and `abandon_offered`'s cleanup case.
- [ ] **Step 3: Apply E-6** as Task 0 listed it. Run each edited test by exact name. Expected: PASS.
- [ ] **Step 4: Run** the new tests. Expected: PASS. Static gates. **Commit** "desktop: lifecycle rows by their command".

## Task 11: The Document Amendments (Design D-1 To D-4)

**Files:** `docs/RFC/desktop-information-architecture-and-editor.md` (D-1), `docs/RFC/pull-request-mode.md` (D-2), `docs/Cycles/wave-06-cycle-04-pull-request-promote.md` (D-3), `docs/Cycles/wave-06-cycle-05-after-the-merge.md` (D-4). As Cycles 01 to 05 did, they are edited on the ticket branch with Git and merge with the ticket, one line per paragraph.

- [ ] **Step 1:** Write D-1 to D-4, each amendment dated and naming vh-p7st2; D-2 and D-3 name the follow-on ticket filed at approval.
- [ ] **Step 2: Check the links.** No test reads these documents. For each relative link the amendments add, check that its target exists from the document's directory (for example `test -e docs/RFC/<target>`), and record the check in the ledger. Expected: every target exists.
- [ ] **Step 3: Commit** "docs: the desktop for pull-request mode".

## Task 12: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved. Then `git merge-tree --write-tree HEAD origin/main`. Expected: no conflicts.
- [ ] **Step 2:** The static gates. Expected: clean.
- [ ] **Step 3: The fast tier**, AGENTS.md's command as written, with `--no-fail-fast`. Expected: PASS, apart from the known desktop-scheduler load flakes, each then passed alone. Record the time (Cycle 05: 6411 s, `--bin manyhands` 1831 s). No SSH-tier target runs: `git diff --name-only origin/main...HEAD` must show no path of AGENTS.md's SSH table.
- [ ] **Step 4: Final review.** A fresh reviewer (the most capable model) reviews the whole branch against the design; a fix wave follows if needed, and after it only the targets whose code or tests changed run again.
- [ ] **Step 5:** Update the Cycle document's Acceptance statuses (through `manyhands-documents`) and the ledger. The orchestrator adds the review-ready comment (gates, tier and time, the named edits applied, the owner's on-screen check if one was asked for) and publishes the branch.
- [ ] **Step 6: After review approval only:** commit any owned edit to the ticket's `ticket.md`, save the status as done with `ticket save`, publish with `item sync`, then run `ticket close --prepare` from the main checkout with the key loaded in ssh-agent, show the owner what will merge, publish and be removed, and `--confirm` after the owner's go-ahead. The close performs the merge. Then, with the owner's go-ahead for each: close vh-fk279 the same way (its branch holds only its ticket); D-5 through `manyhands-documents` (tick Cycle 06's and vh-fk279's boxes in the Wave 06 document; set this Cycle's three documents' status to done; promote the three). Native CI runs after the merge, on main, only when the owner dispatches it.

## Plan Self-Review

| Acceptance or ruling | Task |
| --- | --- |
| A1 | 1 |
| A2 | 4 |
| A3 | 2, 6 (the `setup_pending` words) |
| A4 | 3 |
| A5 | 5, 7 (the header) |
| A6 | 6 |
| A7 | 7 |
| A8 | 2 (`LinkActions`), 8 |
| A9 | 8 |
| A10 | 9 |
| A11 | 10 |
| A12 | 2, 4, 7, 9 (E-1), 12 |
| R-1, R-2, R-3 | 1 |
| R-4, R-5, R-6, R-30 | 4 |
| R-7, R-8, R-9, R-10, R-28 | 2 |
| R-11 | 3 |
| R-12, R-15 | 5 |
| R-13 | 7 |
| R-14 | 5, 10 |
| R-16, R-17, R-18, R-19, R-27 | 6 |
| R-20, R-21 | 8 |
| R-22, R-23, R-24 | 9 |
| R-25, R-26 | 10 |
| R-29 | 2, 4, 6, 7, 8, 9 |
| Review Focus lines | 1, 4, 5, 6, 7, 8, 9 |

Checked: every design Part has a task (A: 1; B: 4; C: 2 and 6; D: 3; E: 5, 7 and 10; F: 6, 7 and 9; G and H: 8; I: 9; J: 10); every field, variant and intent is added in the task that first uses it (`Inspected.checkout` in Task 3, the three intents in Tasks 2, 7 and 9, `Lifecycle::Closing` in Task 5, `Plan` and `LifecycleVerb` in Task 6 with their withdraw and cleanup values in Tasks 7 and 9); the interfaces named across tasks agree (`PrimaryName`, `primary_words`, `repo_sync_words`, `Inspected`, `LinkActions`, `CheckoutProblem`, `Plan`, `LifecycleVerb`, `cleanup_offers`); no placeholder steps; no test target is added, so no CI list changes.
