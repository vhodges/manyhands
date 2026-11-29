---
id: 01M8KMM519F4H41S5QCETPHNM8
title: 'Wave 06 Cycle 06 Design: Desktop For Pull-Request Mode'
manyhands_managed: true
manyhands_kind: document
---
# Wave 06 Cycle 06 Design: Desktop For Pull-Request Mode

Cycle document: [Wave 06 Cycle 06](../Cycles/wave-06-cycle-06-desktop-for-pull-request-mode.md). Ticket: vh-p7st2 (`01M87685PKX0TF007VW1MB1RGJ`), with vh-fk279 folded in. Authority: the [Pull-Request Mode RFC](../RFC/pull-request-mode.md), the Cycle document's Product-Owner Decisions, and Wave 06 Cycles 02 to 05, whose library paths this Cycle gives a desktop.

Status: **draft**, revision 1, 2026-11-29. Not yet independently reviewed.

## Intent And Approval Boundary

Give the desktop the pull-request mode that Cycles 01 to 05 gave the command line, using only library calls that are public on main today, and name the configured primary branch everywhere. Direct mode keeps its requests, dialogs, steps and words, apart from the primary's name. This design changes no library, CLI, schema or golden.

## Conventions

- Names are cited as `file` and `function`. Line numbers are approximate, at `af80f5bb` (main `05b73b56` merged into the ticket branch). Task 0 re-checks every one. Desktop paths are under `src/desktop/`; library paths under `src/repository/` unless they start with `src/`.
- "The primary" is the repository's configured primary branch; "`<primary>`" in a word table is its name as Part A gives it.
- "A pull-request repository" is one whose `repo list` summary has `configuration.integration` `pull_request` (Baseline Fact 4).
- "The link" is a `PullRequestDto { source, target, forge, url }` (`read/dto.rs` about 153).
- "A verb" is the desktop's name for a lifecycle request: close, promote, withdraw or cleanup (Part F).

## Baseline Facts

1. **How the desktop reaches the library.** The desktop is a module of the binary crate (`src/main.rs` line 3, `mod desktop;`) and uses only `pub` library items. Mutations go through `RepositoryService::prepare` (`mutation/confirm.rs` about 311) and `execute` (`mutation/execute.rs` about 47); the desktop's `Intent` (`services/requests.rs` about 69) is built into a `Mutation` by `Intent::build` (`services/requests/build.rs` about 48). Reads run inside `Services::read` against the service's read methods; the automatic poll calls `poll_publication_remote` and `poll_setup` directly (`services/mod.rs` about 335-372).
2. **Requests the desktop does not have.** `Intent::confirmed` (`requests.rs` about 357) must agree with the library's prepare for every intent (`services/requests_tests.rs` `confirmed_agrees_with_prepare_for_every_intent` about 307, over `every_intent` about 35), and each intent builds its own command (`every_intent_builds_its_own_command` about 327). The library's confirmed `Mutation::RepoSetupCancel(RepoSetupCancelInput { root })` (`mutation/bind/setup_cancel.rs` about 45), `Mutation::TicketWithdrawClosure(TicketWithdrawClosureInput { root, id })` (`mutation/bind/lifecycle_verb.rs` about 68) and `Mutation::ContextCleanup(ContextCleanupInput { root, id })` (`mutation/bind/cleanup.rs` about 39) have no `Intent`.
3. **The literal "main".** `SHARE_MAIN` "Share main" (`model/activity/copy.rs` about 83); `SHARE_MAIN_SET_UP` "Share main…" (`view/sidebar.rs` about 13); `Intent::label` "Share main" for `RepoSync` (`requests.rs` about 457), while `label_in` (about 408) already names the primary or "the primary branch"; `SHARE_MAIN_SHARES` "Share main shares main." and `MAIN_NAME` "main" (`model/repository_state/words.rs` about 52 and 54, used about 122 and 150 and by `model/activity/states.rs` about 114); the fallback "main" in `model/activity/requests.rs` about 149 and `model/operations/progress.rs` about 147. "Main branch" in `view/add_repository/copy.rs` and `DEFAULT_BRANCH` (`view/add_repository.rs` about 89) name the role or a new repository's default, not a configured primary. The configured name is `RepositoryEntry.summary.configuration.primary_branch`, already read at `view/workspace/activity.rs` about 226 and 333, `view/tabs.rs` about 459 and `model/repository_state.rs` about 463; the library sets it only for a valid configuration. The test files name these constants 86 times, in 21 files. vh-fk279's ticket lists the same sites, as of an older main.
4. **What `repo list` carries.** `RepositorySummaryDto` (`read/dto.rs` about 119) has `configuration: ConfigurationDto` (about 206; `integration: Option<String>` is filled by the list, `read/admin.rs` about 326) and `setup: Option<RepositorySetupDto>` (about 138: `id`, `kind`, `state`, `request_id`, `branch`, `remote`, `integration`, `pull_request`).
5. **`repo sync`.** `RepoSyncInput { root }` (`mutation/bind/sync.rs` about 112) is pull-only in a pull-request repository by the registry's state. Its refusal `ResultCode::PrimaryHasLocalCommits` (`src/results.rs` about 653) carries `MutationDataDto::PrimaryLocalCommits(PrimaryLocalCommitsDto { local_commits: Vec<LocalCommitDto { oid, summary }>, complete })` (`mutation/dto.rs` about 2641). The desktop's `classify_sync` (`model/publication.rs` about 377) has no arm for it, so it becomes `SyncOutcome::Failed { code, retry }` (about 415), and Activity's `share_said` (`model/activity/requests.rs` about 306) says "Couldn't share {primary}" with the code's message.
6. **Add repository.** `AddRepositorySheet` (`view/add_repository.rs` about 195) chooses "Share changes through" from the folder's remotes and "Keep on this computer" (`view/add_repository/share.rs`: `Share { remote, location, eligible }` about 61, `location` being the library's redacted fetch location). `submit.rs` (about 82) builds `Intent::RepoEnable { root, primary_branch, identity, slug_prefix }` (`requests.rs` about 77), which `build.rs` (about 66-79) turns into `RepoEnableInput { …, publication_remote: None, integration: None, forge: None }`. After the add succeeds, `Workspace::send_share` (`view/workspace/add_sheet/share.rs` about 24) sends the unconfirmed `Intent::RemoteSelect { root, name }`, built with `integration: None, forge: None` (`build.rs` about 103-108). `RepoEnableInput` (`mutation/bind/repo.rs` about 97-114) takes `publication_remote`, `integration: Option<Integration>` and `forge: Option<ForgeSetting>`; `setup/intent.rs` `for_enable` (about 43-57) takes the given mode, else the forge's default for the remote, else direct, and refuses a pull-request mode with no remote. `src/forge.rs` `recognise(remote_url, setting)` (about 78) and `default_integration(remote_url, setting)` (about 102) are public; `ForgeSetting { kind, web_url, pull_request_url }` and `ForgeKind`'s four kinds are in `src/canonical.rs` (about 106-137). A remote select with no mode keeps the repository's mode (`mutation/bind/remote.rs` `way` about 493). The sheet's copy lives in `view/add_repository/copy.rs`, which `view/add_repository_tests/vocabulary.rs` `frame_copy_uses_the_vocabulary` (about 293) checks: it bans "publish" and its forms and inline literals in `view/add_repository/`.
7. **The setup link.** `repo list` builds a setup's link from the index and the record only: "no remote is read, so a link that needs the remote's URL has none" (`read/admin.rs` about 381-394). `inspect_repository` (`read/admin.rs` about 415) gives the full `RepositorySetupDto.pull_request`. The desktop's `Backend::pending_setup` (`services/mod.rs` about 358) calls `inspect_repository` and keeps only `PendingSetup { path, remote, current_ssh }` (`services/setup_poll.rs` about 44; `pending_setup_of` about 67 answers `None` for an unpublished setup and for a change on the current remote). It runs at each scheduler registration read (`services/scheduler/registration.rs` `read` about 159, called from `services/scheduler/entity.rs` about 386 when the list is read, a repository is activated, or reread) and at each automatic poll (`services/poll.rs` about 119).
8. **The row.** `repository_state` (`model/repository_state.rs` about 218) takes the first of `cant_open`, `setup_pending`, `needs_fixing`, `checking`, `locked`, `needs_attention`, `rest` and `unknown`. `setup_pending` (about 258) acts on a first-time setup only (`kind` `enable`; its comment: a change "leaves its row as it is"), reading "Waiting for setup to merge" when published and "Setup not published yet" otherwise (`words.rs` about 16-21), with no action ("Cycle 06 adds Open pull request page"). `RepoFacts` (about 46) carries `schedule: Option<&RepoSchedule>`. `menu_items` (`model/repository_state/menu.rs` about 63) gives the sentence, the state's action, Check now or Retry now, Share main, Open folder, Settings… and Remove from Manyhands…. A remote select in a pull-request repository, or one that names a mode or a forge, goes through a setup branch (`bind/remote.rs` `way`) and stays unconfirmed (`mutation/command.rs` about 135), so Settings › Remotes' Select there starts a setting change.
9. **The checkout problems.** `inspect_repository` appends `primary_not_checked_out` and `primary_dirty` to `configuration.problems` (`read/admin.rs` about 495-508; the codes in `src/results.rs` about 853-856) for a repository whose registry records a publication remote or which has a pending setup, without changing the configuration's state. `repo list` never carries them, and no desktop code reads them.
10. **The closure state in the desktop.** `Lifecycle { Open, Closed }` (`model/tickets.rs` about 186). `ClosureState::Closing` maps to `Open` at `tickets.rs` about 243 (`TicketRow::from_item`), `model/relations_edit.rs` about 328 and `model/relationships.rs` about 340; `DependencyState::Closing` at `relationships.rs` about 102 and 299. `ReadinessReasonCode::ClosingDependency` is worded as an open one (`blocked_reasons`, `tickets.rs` about 142-181: "Waits for open ticket"). `view/item/details.rs` `lifecycle` (about 199), `view/item/pill.rs` (`PillState::Closed` about 61), `model/edit.rs` `edit_offered` (about 70) and `view/item/sheet/facts.rs` `closure` (about 66-100; `NOT_CLOSED` "Not closed. Use Close ticket… to close it.", `view/item/sheet.rs` about 83) test `== Closed` only. `listed_under` (`model/ticket_view.rs` about 102) lists a closing ticket under Open; the Closing arms of the list's footnote and empty text are unreachable.
11. **The item header.** `lifecycle_action` (`view/item/header.rs` about 134) offers `CLOSE_TICKET` unless the closure is `Closed`, and `APPROVE_AND_MERGE` unless a document's context is not active. `lifecycle_button` (about 298) enables it when its target is ready and no lifecycle is busy; a locked item opens the dialog's Held stage. `lifecycle_target` (about 359) builds `Intent::TicketClose` or `Intent::DocumentPromote`. No desktop code reads the item's `pull_request` (`ItemDto`, `read/dto.rs` about 577), the document's `merged_at` (about 586) or `ClosureDto.merged_at` (about 638), except the draft stand-in (`model/drafts/create.rs` about 143 and 150).
12. **The lifecycle dialog.** `LifecycleDialog` (`view/lifecycle.rs` about 402) holds `plan: Option<Box<LifecyclePreviewDto>>` (about 416), set at confirm only for `PreviewDetailsDto::Lifecycle` (`view/lifecycle/confirm.rs` about 262-265); `confirm_body` draws steps, paths and the Git line only for it (about 390). Its `Phase` (`view/lifecycle.rs` about 361) is grouped into stages (`view/lifecycle/stages.rs` about 36). Steps are `StepKey`s (`model/activity/lifecycle_lines.rs`); a run without its preview takes `steps_by_kind(kind, answer, primary, remote)` (`view/lifecycle/outcome.rs` about 92: Save, Share, Mark as closed, Merge into <primary>, Share <primary>, Tidy up), called only from `view/lifecycle/running.rs` about 92; `stage_step` (about 66) lights them by `ProgressStage`. `outcome_lines` and `MadeReady::of` (`view/lifecycle/made_ready.rs` about 62) read `MutationDataDto::Lifecycle` only. So a pull-request close today shows the direct steps and, on success or `already_closing`, "Ticket closed" with "Nothing was merged into <primary>.". The generic preview arms for `PullRequestClosure`, `PullRequestPromotion` and `ContextCleanup` are in `view/confirm.rs` `detail_fields` (about 806-825).
13. **The pull-request shapes,** all with public fields. `PullRequestClosurePreviewDto { root, action, item_id, slug, branch, primary_branch, remote, context_oid, tracking_primary_oid, closure, retired_context, unheld, pull_request }` (`mutation/dto.rs` about 2052; `action` is `close`, `withdraw` or `new_branch`); `PullRequestClosureMutationDto { action, closure, checkpoint_oid, publication, retired_context, pull_request, blockers }` (about 1890); `PullRequestPromotionPreviewDto { item_id, path, branch, primary_branch, remote, context_oid, remote_context_oid, situation, pull_request }` (about 2195); `PullRequestPromotionMutationDto { item_id, publication, primary_holds, pull_request, blockers }` (about 2104); `ContextCleanupPreviewDto { item_id, kind, slug, branch, primary_branch, remote, context_oid, remote_context_oid, primary_oid, unheld }` (about 474); `ContextCleanupMutationDto { item_id, kind, operation_id, remote_branch, pending, configuration }` (about 545); `SetupMutationDto` (about 1306, with `pull_request`); `SetupCancelPreviewDto` (about 304); `SetupCancelDto` (about 1477). Each mutation DTO has a `#[doc(hidden)] from_stored_for_testing` "for the tests of a front end that builds an answer" (about 560, 1346, 1489, 1911, 2124). `already_closing` is a success code (`src/results.rs` about 693) whose answer carries the data (`mutation/bind/lifecycle.rs` about 1126-1134).
14. **The two poll paths.** The automatic poll answers `RemotePollReport` (`remote/poll.rs` about 1392: operation, completion, times, targets and outcome), with no `merged` list. Check now's `PollMutationDto` (`mutation/dto.rs` about 3073) has `merged`, built by `mutation/bind/poll.rs` `merged_of` (about 364, `pub(crate)`). The desktop's `Disposition` (`model/polling/attempt.rs` about 103) has `Merged` and `Unheld` (about 122-123), mapped one to one from both paths (`services/poll_convert.rs` `disposition` about 478 and `target_disposition` about 267). `AttemptSummary::of` (about 206) counts both as up to date (about 233-237; its comment about 170-171 says "until Cycle 06") and retires only `Closed` and `Promoted` (about 238-242); `model/polling/entry.rs` `text_of` (about 209) and `model/activity/copy/states.rs` `disposition_sentence` (about 185) give them no words.
15. **Retirement.** `retire_after` (`services/scheduler/retire_loop.rs` about 177) runs after each answer. The offers come from `PollSchedule::retire_offers` (`model/polling.rs` about 720), the rows from `retire_offer_rows` (`model/activity/states/items.rs` about 171) with Retire…, run by `Workspace::retire_chosen` (`view/operations/retire.rs` about 78).
16. **Operations.** `LifecycleRow::of` (`model/operations/pending.rs` about 105) takes `Close` or `Promote` rows whose `next_action` is `Resume`; `abandon_offered` (about 249) needs `family == Local`; `ACTION_WORDS` (`model/activity/copy/states.rs` about 262; `Close` "Closing" about 297) names a row by its action. Resume (`view/operations/resume.rs` about 42) reopens `Intent::TicketClose` or `DocumentPromote` (about 82-85). The library lists cleanup records as `Close` or `Promote`, with `attribution.command` `context cleanup` (`read/status.rs` `cleanup_named` about 583), and other records with their reservation row's command (`OperationAttributionDto.command`, `read/dto.rs` about 1064).
17. **The link table.** `pull_request_links` (`discovery.rs` about 2945) is read only by `pub(super)` per-item functions (`pull_request_links.rs` about 11-86). `show_item` (`read/items.rs` about 2602) fills `ItemDto.pull_request` from it, null for a closed ticket (Cycle 05 decision 10) and for a document the primary holds (Cycle 04 decision 3).
18. **Clipboard and links.** `cx.write_to_clipboard(ClipboardItem::new_string(..))` (`view/item/details.rs` about 149, `view/settings/keys/reads.rs` about 64), read back in tests by `cx.read_from_clipboard()`; `cx.open_url` (`view/editor.rs` about 242), read back in tests by `cx.opened_url()` (`services/links_tests.rs` about 501).
19. **Test support.** `Fixture` (`test_support/fixtures.rs`: `create_repository_on(name, primary)` about 197, `commit_ticket` about 463, `commit_closed_ticket` about 415); `DelayingBackend` (`test_support/delaying.rs`): `answer_next_prepare(command, envelope)` (about 238) replaces the next prepare's answer after the real one runs, and `answer_job(kind, envelope)` (about 191) skips the library call; it records job and read kinds, not inputs. The shell's `requests(cx, predicate)` (`view/harness.rs` about 543) reads what was submitted; `view/item/header_tests.rs` `show_read` (about 541) injects an item read. Desktop tests run as `--features desktop-test-support --bin manyhands`.
20. **The lock.** `model/lifecycle_lock.rs` `UNLOCKED_STEPS = ["confirmed", "context_synchronized"]` (about 109); `rows_read` (about 168) keeps a `Close` or `Promote` row's kind, item, step, operation and time, not its command. A closure record's steps (`closure/record.rs` about 37-44) do not tell a new-branch record from a close, and a new-branch close's command is `ticket close`. The lock words are `CLOSING` "Closing…" and `MERGING` "Merging…", by kind (`view/item/lock.rs` about 41-57).
21. **Generic confirmation.** `view/confirm.rs` `confirm` (about 187) and `confirm_followed` (about 200) serve abandon, repo remove and republish; Add repository enables through `confirm_followed`.

## Part A: The Primary's Name (Decision 3, vh-fk279)

1. One model function, `primary_words(summary: &RepositorySummaryDto) -> PrimaryName`, gives the name: `configuration.primary_branch` when set; else a first-time setup's `pull_request.target`; else none. `PrimaryName` renders as the name, or as "the primary branch" when none (R-1).
2. The repository action is `repo_sync_words(name, pull_request: bool)`: "Update <primary>" in a pull-request repository, "Share <primary>" in a direct one; "…" is added where the action opens Settings › Remotes for want of a remote, as today (R-2).
3. Every site in Baseline Fact 3 takes these: the menu's item (`menu.rs` about 103-105), the sidebar's set-up item, `Intent::label` for `RepoSync` (shown only where no repository is known; it says "Share the primary branch"), `label_in` (which takes the mode as well as the name), `SHARE_MAIN_SHARES` ("Share <primary> shares <primary>."; "Update <primary> brings in <primary> from <remote>." in a pull-request repository), `MAIN_NAME`'s two uses, and the two fallbacks. The constants become functions of `PrimaryName`; the role words "Main branch" and the new repository's default `main` stay.
4. `primary_has_local_commits`: `classify_sync` gains `SyncOutcome::PrimaryAhead { commits: Vec<String>, complete }` from `PrimaryLocalCommitsDto`; Activity says "Couldn't update <primary>: it has commits <remote> doesn't have", lists the summaries (with "and more" when `complete` is false), and says "Move them to a branch for a pull request, then update again." No retry is offered (R-3).

## Part B: Add Repository (Contract 2)

1. When the chosen share is a remote, the sheet shows "How changes reach <primary>": **By pull request** or **Directly**, preset by `forge::default_integration(Some(location), setting)` (R-4). "Keep on this computer" shows no choice and is direct.
2. When `forge::recognise(Some(location), None)` is `None`, the sheet shows the forge's fields first: **Kind** (Bitbucket Cloud, Bitbucket Data Center, GitHub, GitLab) and **Web address** (optional text). The preset is computed again with the setting once Kind is chosen, unless the person has chosen the mode (the choice is kept once touched). No `pull_request_url` template (R-5).
3. **Pull-request mode:** `Intent::RepoEnable` gains `publication_remote: Option<String>`, `integration: Option<Integration>` and `forge: Option<ForgeSetting>`; the sheet sends the remote, `Integration::PullRequest` and the forge setting when one was entered, and `send_share` sends no remote select after it. The enable's confirm shows the library's setup preview as today; its answer is `MutationDataDto::Setup` with the link, which the confirmation's answer shows with the link actions (Part C item 4, U-5), and the row then reads "Waiting for setup to merge" (R-6).
4. **Direct mode:** the sheet sends today's `RepoEnable` (the three new fields `None`) and today's remote select after it, so a direct add is unchanged.
5. New words live in `view/add_repository/copy.rs` and the vocabulary table, with "share" for "publish" (R-30). The focus order gains the new controls after "Share changes through", in order; Task 4 writes their rows in the sheet's focus table test-first.

## Part C: A Pending Setup (Contract 3)

1. **The scheduler keeps what inspect gives.** `Backend::pending_setup` becomes `Backend::inspected(root) -> Option<Inspected>`, `Inspected { setup: Option<PendingSetup>, link: Option<PullRequestDto>, setup_kind, checkout: Option<CheckoutProblem> }`, from the same one `inspect_repository` call; `pending_setup_of` is unchanged. The registration read and the automatic poll store `link`, `setup_kind` and `checkout` on the repository's `RepoSchedule`, where `RepoFacts.schedule` reads them (R-8).
2. **The row.** A published first-time setup reads "Waiting for setup to merge" as today; its menu gains "Open pull request page" (only with a URL), "Copy link" and "Cancel setup…", and loses Share and Update, which a pending first-time setup refuses. An unpublished one reads "Setup not published yet" and offers "Cancel setup…" only (K-7). A published setting change keeps the row's state; the sentence gains "A setting change is waiting for its pull request to merge into <primary>." and the menu the same three items (R-9).
3. **Cancel setup…** is a new confirmed `Intent::RepoSetupCancel { root }` (job kind `RepoSetupCancel`), sent through the generic `confirm` (Baseline Fact 21), whose preview is `SetupCancelPreviewDto`'s fields (already rendered by `detail_fields`); on its answer the repository list is read again (R-10).
4. **The link actions.** One model type, `LinkActions::of(&PullRequestDto)`: with a URL, "Open pull request page" (`cx.open_url`) and "Copy link" (the URL to the clipboard); without, the sentence "Open a pull request from <source> into <target>" and "Copy branch name" (`source` to the clipboard) (R-7). Every place this Cycle offers a link uses it: the row's menu, the Add's answer, the lifecycle dialog's Done stage and the item header.
5. **`setup_pending` refusals.** A lifecycle prepare or confirm answered `setup_pending` says "<repository>'s setup hasn't merged yet. Closing and approving wait until a check sees it on <primary>." in place of the generic failure (R-27).

## Part D: The Checkout Warning (Contract 4)

1. `Inspected.checkout` is `NotOnPrimary` for the problem `primary_not_checked_out` and `Dirty` for `primary_dirty` (Baseline Fact 9).
2. `repository_state` gains `off_primary` after `needs_attention` and before `rest`: "Not on <primary>" or "<primary> has changes", tone warning, no action, with the sentence "Merges into <primary> aren't noticed until this folder is back on <primary> with no changes." (R-11). A repository the scheduler does not read has no `Inspected` and no warning (K-5).

## Part E: The Closing State (Contract 5)

1. `Lifecycle` gains `Closing`. Each arm of Baseline Fact 10 that maps `ClosureState::Closing` or `DependencyState::Closing` to `Open` maps it to `Closing`; every reader that asks "is it open" asks `!= Closed`, so filters, counts and readiness keep the library's rule that a closing ticket counts as open (R-12).
2. Words: the pill "Closing"; the list's marker "Closing" under Open and All; the facts' closure sentence "Closing: recorded by <closed_by> on <closed_at>, waiting for its pull request to merge into <primary>." in place of `NOT_CLOSED`; `ClosingDependency` reads "Waits for closing ticket: <names>" (R-15); a related row's state "Closing".
3. The header: `lifecycle_action` offers "Withdraw closure…" for a closing ticket and "Close ticket…" for an open one; Edit is offered as for an open ticket (R-13).
4. The lock words become "Closing ticket…" for an unfinished close (in place of "Closing…", which the state now uses), "Withdrawing…" for a withdraw and "Cleaning up…" for a cleanup; `rows_read` keeps the row's verb (Part J) to choose them (R-14).

## Part F: The Lifecycle Dialog's Pull-Request Paths (Contracts 6, 7 and 10)

1. **The verbs.** The desktop's `LifecycleVerb { Close, Promote, Withdraw, Cleanup }` names the request: `Intent::TicketClose`, `DocumentPromote`, the new `TicketWithdrawClosure { root, id }` and the new `ContextCleanup { root, id, kind }` (`kind` for the heading; the mutation takes `root` and `id`). Both new intents are confirmed; whether each stops at safe points follows the library's cancellation list (`mutation/progress.rs` `cancel_parent`), which Task 0 reads.
2. **The plan.** `plan` becomes `Option<Plan>`, `Plan { Direct(Box<LifecyclePreviewDto>), PullRequestClose(Box<PullRequestClosurePreviewDto>), PullRequestPromote(Box<PullRequestPromotionPreviewDto>), Cleanup(Box<ContextCleanupPreviewDto>) }`, set at confirm from the preview's details. Every reader of `plan` that reads a direct preview matches `Plan::Direct` and behaves as today (R-16).
3. **The steps,** from the plan, or by verb and mode for a run without its preview (`steps_by_kind` gains the verb and `pull_request: bool`):

   | Path | Steps |
   | --- | --- |
   | Pull-request close (`close`) | Save · Bring in <primary> and share with <remote> · Record the closure · Share the branch with <remote> |
   | New branch (`new_branch`) | Start a new branch from <primary> · Record the closure · Share the branch with <remote> · Remove the old copy |
   | Withdraw (`withdraw`) | Bring in <primary> and share with <remote> · Withdraw the closure · Share the branch with <remote> |
   | Pull-request promote | Save · Bring in <primary> and share with <remote> · Share the branch with <remote> |
   | Cleanup | Delete <branch> on <remote> (only when the preview has a remote tip) · Remove the copy on this computer |

   New `StepKey`s: `NewBranch`, `RecordClosure` and `ShareBranch` (Task 6), `Withdraw` (Task 7) and `DeleteRemote` (Task 9); `Plan::Cleanup` arrives with the cleanup intent in Task 9. Lighting by stage never goes back: a stage lights the latest step it can name at or after the one already lit, so a push after the closure's recording lights `ShareBranch` (R-17). Which stages each path emits, in order, is U-1, settled test-first at Task 6's design checkpoint.
4. **The Ask stage** shows the steps and, for a new branch and a cleanup, the preview's `unheld` entries as a list of paths and changes ("<primary> doesn't hold these changes"), and the old copy or the remote tip that goes.
5. **Outcomes** (R-18):

   | Answer | Header | Lines |
   | --- | --- | --- |
   | Pull-request close, `ok` | Closure recorded | "Recorded on <branch>." · Shared or Sharing pending · the link |
   | `already_closing` | Already closing | "The branch already holds a closure." · the link |
   | New branch, `ok` | Closure recorded on a new branch | "The old copy was removed." · the link |
   | Withdraw, `ok` | Closure withdrawn | "The pull request stays open: decline it on the forge, or close the ticket again later." |
   | Promote, `ok` | Ready for a pull request | Shared, or Already shared · the link |
   | Promote, `already_applied` with a link | Already approved | "Saves made since were shared." or nothing new · the same link |
   | Promote, `already_applied` with `primary_holds` | Already in <primary> | "<primary> already holds this document." |
   | Cleanup, `ok` | Cleaned up | "Deleted <branch> on <remote>.", "<branch> was already gone from <remote>." or "No remote branch to delete." · "Removed the copy on this computer." |
   | Cleanup, `pending` | the stopped stage | the pending reason's words, from the library's code message |

6. **"Approve…".** In a pull-request repository the header's document action reads "Approve…", the dialog's title "Approve <short> for a pull request?", running "Sharing…", done as above and failed "Couldn't finish approving". "Close ticket…" keeps its words; done reads as above (R-19).
7. **Made-ready** stays the direct close's (`MutationDataDto::Lifecycle`); a pull-request close makes nothing ready.

## Part G: The Item's Link (Contract 8)

The item header gains a "Pull request" control after Share when the item's read gives `pull_request`: its menu holds the link actions of Part C item 4. It is absent when `pull_request` is null, so a closed ticket never shows one (R-20).

## Part H: `merged_at` (Contract 9)

A closed ticket's closure sentence reads "Closed by <closed_by> on <closed_at>; reached <primary> on <merged_at>." when `closure.merged_at` is set, and as today otherwise. A document's facts gain "Reached <primary>: <merged_at>" when `merged_at` is set. The details view gains the same "Merged at" row beside "Closed at". Times are shown as given, as `closed_at` is today (R-21, K-9).

## Part I: Clean Up (Contract 10)

1. `AttemptSummary` gains `cleanup: Vec<AttemptTarget>`: every `Merged` and `Unheld` target with an ID and kind from a completed attempt. Neither counts as up to date any more (E-3). The poll's automatic retirement is unchanged (R-22).
2. `PollSchedule::cleanup_offers(root)` gives them, as `retire_offers` gives its own, less those whose cleanup is queued, running or done since; Activity's `cleanup_offer_rows` beside `retire_offer_rows`: for `merged`, "<name> is merged into <primary>, but its branch is still on <remote>" with **Clean up…**; for `unheld`, "<name> is closed, but its branch has changes <primary> doesn't have" with **Review and clean up…**.
3. The item header offers "Clean up…" for a ticket whose closure state is `Closed`, with an active context, while nothing locks the item. A document is never offered Clean up from its header: its `merged_at` is also set while a new edit of an already-merged document is in progress (the documents skill, "After the merge: cleanup"), so only the poll's `merged` offers it (R-23).
4. Clean up opens the lifecycle dialog with `Intent::ContextCleanup` (Part F); `not_done_on_primary` keeps its words (`view/lifecycle/prepare.rs` about 89-91) (R-24).

## Part J: Operations (Contract 11)

1. `LifecycleRow` and the lock's row gain `verb: LifecycleVerb`: `Withdraw` when `attribution.command` is `ticket withdraw-closure`, `Cleanup` when it is `context cleanup`, otherwise `Close` or `Promote` by the action (R-25, U-3).
2. A row's words follow the verb: "Withdrawing the closure of <name> didn't finish", "Cleaning up <name> didn't finish"; Close and Promote keep `ACTION_WORDS`.
3. Resume opens the dialog with the verb's intent.
4. A cleanup row with an operation ID offers "Abandon…" through the existing `Intent::OperationAbandon` and the generic confirm; the library answers `busy` while a live run holds it and refuses once its delete was observed, and the desktop shows that answer. Other lifecycle rows offer no abandon, as today.
5. A new-branch record at `confirmed` is not locked (R-26, K-4).

## Testing

Desktop-only, so AGENTS.md's fast tier is the whole gate. Every new test is a desktop unit test in `--bin manyhands` with `--features desktop-test-support`, at the cheapest layer:

- **Model tables, no window** (the default): `primary_words` and `repo_sync_words` (A1); the preset and the requests the Add model sends (A2, as a pure function of the sheet's choices where the sheet allows); `repository_state` and `menu_items` for each setup and checkout case (A3, A4; the tables in `model/repository_state_tests/`); the closure mappings and their words (A5); `LinkActions::of` (A3, A8); `AttemptSummary::of` and `cleanup_offers` (A10); `LifecycleRow::of` and the lock's verb (A11). Variations go in one table per function.
- **Shell tests** only where behaviour needs a window: submitting an intent (`shell.requests`), enablement of a header action (`show_read`, `assert_live`), the lifecycle dialog's stages with canned previews and answers (`answer_next_prepare`, `answer_job`, the DTOs' `from_stored_for_testing` and public fields), and the link actions' effects read through `cx.opened_url()` and `cx.read_from_clipboard()`.
- **No real pull-request lifecycle** runs in a desktop test: no non-SSH publication remote can be selected (R-29).
- **No appearance tests**: nothing asserts icons, colours, layout or that a view renders.
- The three new intents join `every_intent` (E-1), so `confirmed_agrees_with_prepare_for_every_intent` checks each against the library.
- No new test target, so no CI list changes.

## Named Edits To Pre-Existing Tests

- **E-1** `services/requests_tests.rs` `every_intent` (about 35): `RepoEnable` gains its three fields (`None`); `RepoSetupCancel`, `TicketWithdrawClosure` and `ContextCleanup` are added; `every_intent_builds_its_own_command` (about 327) gains `repo setup-cancel`, `ticket withdraw-closure` and `context cleanup` in its expected list; any per-intent table beside them (for example about 251) gains its rows. Additive.
- **E-2** The primary's name: every test that names `SHARE_MAIN`, `SHARE_MAIN_SET_UP`, `SHARE_MAIN_SHARES` or `MAIN_NAME` (86 references in 21 files at planning) calls the function for its fixture's primary instead. Where the fixture's primary is `main` the expected text is unchanged. Where a test pins the fallback for an unknown name ("main"), it now pins "the primary branch". Task 0 lists each test.
- **E-3** `model/polling_schedule_tests.rs` `attempt_summary_counts` (about 9): the `Merged` and `Unheld` rows (about 40-41) leave the up-to-date count and enter `cleanup`; the expected counts and the comment about 45 change.
- **E-4** `model/activity_tests/states_copy.rs` `state_copy_table` (about 19): the `Merged` and `Unheld` rows (about 87-88 and 99-100) and the comment about 81, which groups them under "not shared yet", follow Part I's words.
- **E-5** `model/repository_state_tests.rs` `a_setup_pending_repository_reads_waiting_not_needs_fixing` (about 437): its "no action" assertion reads the new menu; the menu table (`model/repository_state_tests/menus.rs`) gains the setup and checkout rows.
- **E-6** Any test that pins "Closing…" as an unfinished close's lock words, or the lock's rows without a verb (`model/lifecycle_lock_tests.rs`), reads the new words and fields. Task 0 lists them.
- **E-7** `view/add_repository_tests/vocabulary.rs` `frame_copy_uses_the_vocabulary` (about 293): its vocabulary table gains the mode choice's and the forge fields' words. Additive.
- **E-8** `view/add_repository_tests/keyboard.rs` `add_and_create_by_keyboard`: the focus order gains the new controls after "Share changes through", which shifts the later rows. Additive in intent: the existing controls keep their order relative to each other.
- The Task 0 sweep adds what these miss as E-9 onwards, each with its reason, under the owner's test-edit approval. An edit that removes, weakens or reverses an assertion's intent stops for the owner.

## Document Amendments

- **D-1** The [desktop RFC](../RFC/desktop-information-architecture-and-editor.md): "Discussion, lifecycle and recovery" (the repository action's names, Withdraw closure…, Clean up…, the link actions, "Approve…" in a pull-request repository) and "Onboarding and credentials" (the mode choice and the forge fields), each dated and naming vh-p7st2.
- **D-2** The [Pull-Request Mode RFC](../RFC/pull-request-mode.md): "The pull request link" (decision 1: the desktop offers a link from its item; `repo inspect`'s listing is a follow-on ticket's) and "Desktop" (delivered, with R-5's forge fields and R-11's scope of the warning).
- **D-3** [Wave 06 Cycle 04](wave-06-cycle-04-pull-request-promote.md): a dated note on decision 12 and K-10 naming the follow-on ticket.
- **D-4** [Wave 06 Cycle 05](wave-06-cycle-05-after-the-merge.md): a dated correction of K-13 (no desktop code read `pull_request` before this Cycle).
- **D-5** At closure, with the owner's go-ahead, through `manyhands-documents`: Cycle 06's checklist and vh-fk279's in the Wave 06 document; this Cycle's three documents' status set to done; then the three promoted.

As Cycles 01 to 05 did, the RFCs and earlier Cycle documents are edited on the ticket branch with Git and merge with the ticket, one line per paragraph.

## Rulings

Each ruling: what, why, and the cost if wrong.

- **R-1** The primary's name comes from the configuration, else a first-time setup's link target, else "the primary branch" — the setup's target is the configured primary to be, and the role word reads correctly in every sentence — a wrong name would show until the next list read.
- **R-2** "Update <primary>" in a pull-request repository, "Share <primary>" in a direct one, by `configuration.integration` — the RFC's words, and the mode the library itself reads for `repo sync` — a repository whose configuration cannot be read shows "Share".
- **R-3** `primary_has_local_commits` lists the commits and offers no retry — retrying cannot succeed until they move — the person reads the way out from the words.
- **R-4** The preset comes from the library's `default_integration` on the redacted location — the same rule the CLI applies, and the desktop sends the chosen mode explicitly, so a redaction that hides the host only changes the preset (U-2) — a preset of direct for a forge the person must change by hand.
- **R-5** Kind and web address only, no `pull_request_url` template — the four forges cover the owner's use; the template is an expert's setting the CLI keeps — a fifth forge needs the CLI (K-10).
- **R-6** Pull-request mode sends one enable with the remote, the mode and the forge; direct mode keeps today's two requests — the RFC's "the remote is chosen in the same sheet, because the setup commit carries it", and an unchanged direct path — a direct add keeps its two requests.
- **R-7** One `LinkActions` for every place a link is offered, "Copy branch name" when there is no URL — one rule, and the RFC's "names the source and target branches so that the person can open the pull request by hand" — none.
- **R-8** The setup link and the checkout come from the scheduler's own inspection, kept on `RepoSchedule` — `repo list` has no URL by design (Baseline Fact 7), and the scheduler already inspects each polled repository — both are as fresh as the last registration read or poll (K-5).
- **R-9** A setting change keeps the row's state and adds a sentence and the link items; a first-time setup's menu drops Share and Update — a change leaves the repository working, a first-time setup refuses writes — none.
- **R-10** Cancel setup… through the generic confirm — its preview is a few fields the generic dialog already renders — none.
- **R-11** The checkout warning is a row state after Needs attention and before the rest — it does not stop writes, but detection waits on it, which outranks "N to share" and "Up to date" — "N to share" is hidden while the warning shows.
- **R-12** Closing counts as open wherever the desktop asks "is it open" — the library's rule (Cycle 03 decision 9) — none.
- **R-13** A closing ticket offers Withdraw closure… and not Close ticket…, and keeps Edit — Close would only answer `already_closing`; the RFC allows edits while the closure is provisional — a person who wants the link again reads it from the Pull request control (Part G).
- **R-14** Lock words by verb, and "Closing ticket…" for an unfinished close — the state now owns "Closing" — a changed word in Activity and the tab.
- **R-15** `ClosingDependency` reads "Waits for closing ticket" — the RFC's "Its dependents show as blocked by a closing ticket" — none.
- **R-16** One dialog with a `Plan` enum, not a second dialog — the lifecycle dialog already holds saving first, Held, Stale, stop at a safe point, credentials, resume and Activity's lines, which a second dialog would repeat — every direct reader of `plan` is touched; the direct lifecycle tests guard it.
- **R-17** Step lighting never goes back — a pull-request path pushes twice (its synchronization, then its branch), so a stage alone cannot name the step — a step lit late; settled by U-1 at Task 6's checkpoint.
- **R-18** The outcome words of Part F's table — the RFC's names, and what each answer means — a word the owner changes in review.
- **R-19** "Approve…" and "Approve <short> for a pull request?" in a pull-request repository — "and merge" is false there — a word the owner changes in review.
- **R-20** The Pull request control appears only when `show` gives a link — the library decides outstanding, so a closed ticket and a merged document never show one — a link given by another clone is not offered (the RFC's "Other clones do not see it").
- **R-21** `merged_at` shown as given, next to `closed_at` — the same format as today's `closed_at` — UTC times (K-9).
- **R-22** `Merged` and `Unheld` become cleanup offers and leave the up-to-date count — nothing in production reads that count (Baseline Fact 14) — none.
- **R-23** The header's Clean up… for a closed ticket with an active context and no lock, and for no document — a closed ticket's branch cannot hold a Manyhands edit after its closure, so whatever it holds is listed as `unheld` in the preview; a document's `merged_at` is also set during a new edit, and a header offer there would invite the person to throw that edit away — a merged document whose branch the poll does not report `merged` is not offered (K-6).
- **R-24** Cleanup runs in the lifecycle dialog — it is a lifecycle record with stops, holds, resume and progress (Cycle 05 decision 7) — as R-16.
- **R-25** A row's verb from `attribution.command` — the only field that tells a cleanup or a withdraw from a close (Baseline Fact 16) — a withdraw listed before its reservation row exists reads as a close (U-3).
- **R-26** A new-branch record at `confirmed` stays unlocked — the list cannot tell it (Baseline Fact 20), and locking every `confirmed` close would lock a close stopped at its synchronization, which today stays editable so the person can fix it — the person meets a save refused by the library's hold (K-4).
- **R-27** `setup_pending` has its own words in the lifecycle dialog — Cycle 02's K-9 left it generic — none.
- **R-28** Settings › Remotes' Select keeps its request and shows its answer as today; the row offers the change's link (Part C) — decision 4 keeps setting changes out of the desktop's design — the link is one click further away.
- **R-29** Desktop tests use canned pull-request answers only — no non-SSH publication remote can be selected (RFC, Testing), and the library's own tests and Cycle 03's SSH case cover the paths — a library shape change that the canned answers do not follow; the DTOs' `from_stored_for_testing` follow the stored shapes.
- **R-30** New Add copy says "share", never "publish", and lives in the copy module — `frame_copy_uses_the_vocabulary` — none.

## Known Limits

The Cycle document's K-1 to K-10.

## Unverified

- **U-1** The progress stages each pull-request path and the cleanup emit, in order (`mutation/progress.rs` and the runners' events). Settled at Task 6's design checkpoint, by a test-first table of stage sequences to lit steps for each path.
- **U-2** That `src/results.rs` `redact_url` keeps the host and path `forge::parse` reads, for `ssh://` and scp-like remotes. Task 0 reads it; Task 4's preset table pins the four forges and an unrecognised host.
- **U-3** Whether a withdraw record's `attribution.command` is set before its reservation row exists. Task 0 reads `read/status.rs`; if it is not, R-25's cost stands and the ledger records it.
- **U-4** How the item pane reaches its repository's summary (the primary's name and the mode), for "Approve…" and Part A. Task 0 names the accessor (the tabs read it, Baseline Fact 3).
- **U-5** How `confirm_followed`'s answered phase shows an answer, for the Add's link. Task 0 reads `view/confirm.rs`; Task 4 adds the link actions there.
- **U-6** Which tests pin the closing-as-open arms and the list's unreachable Closing arms. Task 0's sweep; at planning only the fixture guard in `model/tickets_tests.rs` about 139 was found.
- **U-7** How the test doubles (`test_support/delaying.rs`, `test_support/polling.rs`) answer `Backend::pending_setup` today, which `Backend::inspected` replaces. Task 0 reads them.

## Design Checkpoint Obligations

Task 6 starts with a design checkpoint before any code: the stage sequences of U-1 read from the library for every path, the lit-step table and the outcome table of Part F item 5 for every path written in the ledger, and the rows of the paths that exist in Task 6 (the pull-request close, the new branch and the pull-request promote) written as failing tests; the withdraw and cleanup rows follow in Tasks 7 and 9. A fresh reviewer checks the tables against the library, and the orchestrator posts them on the ticket. A sequence that cannot be lit without going back, or an answer that fits no row, stops for the owner.

## Alternatives Rejected

- A dedicated pull-request dialog beside the lifecycle dialog: it would repeat saving first, holds, stale consent, stop, credentials, resume and Activity's lines (R-16).
- The cleanup through the generic confirm: a cleanup stops, holds and resumes as a lifecycle record (R-24).
- The setup link and the checkout warning from `repo list`: a library change that decision 1's desktop-only scope avoids, and `repo list` reads no remote by design (R-8).
- Locking every `confirmed` close in a pull-request repository (R-26).
- Arrival rows (decision 2), the link listing (decision 1), Settings' mode change (decision 4).

## Risks

- **The lifecycle dialog is shared with direct mode.** `Plan` touches every reader of the preview. The direct lifecycle tests are unchanged and guard it; the fast tier runs them all at review-ready.
- **The primary's name touches 21 test files** (E-2). Most keep their text, because their fixtures' primary is `main`; Task 1 lists each edit.
- **gpui-kit focus and sheet behaviour in the Add sheet's new controls**, as Wave 04 Cycle 05a met (repeated close, no blur in tests). The new controls' focus rows are written test-first, read after a draw, with dispatched actions.
- **A busy prepare retried on the test clock** hung Wave 04 Cycle 05a's tests; canned answers here never answer `busy` unless a row asks for it with a held clock.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning | The desktop sends no mode or remote at enable | ruling | One enable in pull-request mode, today's in direct (R-6) | Baseline Fact 6 |
| Planning | A pull-request close renders the direct steps | ruling | `Plan` and the pull-request steps (R-16, R-17) | Baseline Fact 12 |
| Planning | The automatic poll's report has no `merged` | decision | No arrival rows (Cycle document decision 2) | Baseline Fact 14 |
| Planning | Cleanup records are listed as closes or promotes | ruling | The verb from `attribution.command` (R-25) | Baseline Fact 16 |
| Planning | A setting change started from Remotes is invisible on the row | ruling | The row shows it (R-9) | Baseline Fact 8 |
