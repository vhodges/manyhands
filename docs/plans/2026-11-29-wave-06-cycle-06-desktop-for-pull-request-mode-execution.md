# Wave 06 Cycle 06 Execution Ledger

Ticket vh-p7st2 (`01M87685PKX0TF007VW1MB1RGJ`). Plan: `docs/plans/2026-11-29-wave-06-cycle-06-desktop-for-pull-request-mode-implementation.md` (managed document `01M8KMM5MEX59762M3RSZWQYV9`, approved 2026-11-29 at revision 4, `824a9513`; revision 5 `a9d1f5ff` records the approval). Design: managed document `01M8KMM519F4H41S5QCETPHNM8` (revision 5 `6a2415d3`). Cycle document: managed document `01M8KMM4E2ZGKEJF7D7ZAC49W3` (revision 5 `8325dacd`). The three documents live on their own branches and worktrees (`.manyhands/worktrees/<id>`); implementers read them there and never edit them. This ledger is the record of execution and lives on the ticket branch (Cycle document decision 6).

## Approval

- The owner approved the three documents at revision 4 as recommended, the rulings named for the owner's eye (R-11, R-13, R-18, R-19, R-33, R-34, R-35, R-41, R-42), the named test edits E-1 to E-11 and E-5b, subagent-driven execution with Sonnet 5.5 at high effort as the implementer (the `cycle-implementer` agent) and the most capable model for Task 6a's checkpoint and the final review, and implementation (Cycle document decision 7), on 2026-11-29. vh-fk279 is closed at approval as superseded (decision 8).
- Planning checkpoint comment `01M8KSTD1286QSG4FQGRVR3GY6` (request `01M8KSTVHE15WM0MXR1TH96J3X`), published at `126fad93`. Approval comment `01M8M34K7KHFHS90A6J1DN2J19` (request `01M8M34KVBB9ZXHBMFQHG454NX`), published at `856df69f`.
- Revision 5 of the documents (the approval's edits only, not independently reviewed): saves `01M8M32T59A9Z4NVRZJM42EDZJ`, `01M8M335P5M66MX5CK0E3RS1YQ`, `01M8M33HNREJBHTED5M60D1ZQ7`; syncs `01M8M32TRW544CXF9BM49QF4PQ`, `01M8M3369SMAWJ0V2R3PTC3WGV`, `01M8M33JA6KH5WFV4Y1GFAA3SX`, each `published`.
- Follow-on ticket vh-5qq1g (`01M8M2Y06QV19AY13M601VD8B9`), `repo inspect` lists the outstanding pull request links this clone has given (decision 1): created (request `01M8M2Y0TR0WM07E43BVG5FKW8`) and published (sync `01M8M2YJFB2VDXQRYYQ48HDB6W`).
- vh-fk279 (`01M84H83Q65MCH42FYBS1WR5WP`): its branch held only its ticket file and its worktree was clean, with nothing ignored. Comment `01M8M2Z6QWP77E6NM7ZJ9RSNGZ` (request `01M8M2Z7BA5EQR76WB0YHQARX2`, published, main merged in first); status `superseded` saved (`01M8M2ZTDTY7XKEMQCJWWF1RHK`) and published (`01M8M2ZW452S0EM4Q7132RRG56`); its `ticket close` prepared (the preview: the ticket file and the comment merged into main, main published, the branch, worktree and remote branch removed), shown to the owner, prepared again unchanged (confirmation `01M8M3FV4Q1MGA1VQQESDCT5GX`) and confirmed after the owner's OK (request `01M8M3G5SHMWRA9P9T2K49KCA0`): `ok`, `cleanup` `complete`, `publication` `published`, `made_ready` empty; `ticket show` reads it `closed` at 2026-11-29T16:51:46Z, context `primary`, status `superseded`; main moved to `4d5590d7`; `operation list` empty.

## Task 0

- Step 1: `git fetch origin`; `origin/main` is `05b73b56`, unchanged since planning. HEAD before and after `git merge origin/main`: `856df69f` (already up to date; main was merged at `af80f5bb` during planning, never rebased). `git merge-base --is-ancestor origin/main HEAD` holds; the worktree is clean apart from the ignored `.superpowers/` workspace. `git diff --stat af80f5bb HEAD -- src tests schemas skills .agents docs/RFC Cargo.toml Cargo.lock .github` is empty: since the documents' baseline only ticket and comment files changed. `origin/main:AGENTS.md` equals the worktree's.
- Main moved with vh-fk279's close (`4d5590d7`, its ticket file and comment only). Merged into the ticket branch: HEAD `856df69f` before, `864fc2bb` after, no conflicts; `git merge-base --is-ancestor origin/main HEAD` holds. No source changed.
- Follow-on ticket: vh-5qq1g (`01M8M2Y06QV19AY13M601VD8B9`).
- Step 2 (a read-only research agent on Sonnet 5.5; its table verbatim in Appendix A): 247 citations of design Baseline Facts 1 to 27 checked at `856df69f`: 244 `ok`, 2 `moved`, 1 `changed shape`, 0 `missing`. Moved: Fact 6's `NAMES` is in `view/add_repository_tests/vocabulary.rs:29` (`vocabulary_table.rs` holds `EXCEPTIONS`); Fact 23's `apply_prepare` starts at `view/confirm.rs:400` (436 is its `Phase::Answered` assignment). Changed shape: Fact 12's last claim, that a pull-request close today shows "Nothing was merged into <primary>.", holds for Activity (`Reach::of(envelope, None)`) but not for the dialog, which calls `Reach::of(envelope, self.reached)` (`view/lifecycle/running.rs:227`); a pull-request close reports `publishing`, which `stage_step` maps to `SharePrimary`, and `past(StepKey::Merge)` then makes `integrated` true, so the dialog says "Merged into <primary>" (checked by the orchestrator against `model/activity/lifecycle_lines.rs:153-187` and `view/lifecycle/outcome.rs:71-84`). Ruling 0-1. Unverified by the agent: Fact 16's command names, Fact 24's withdraw "no recording", Fact 27's "only Activity's row says Couldn't add"; Tasks 6a and 4 read them.
- Step 3 (a second read-only research agent on Sonnet 5.5; verbatim in Appendix B):
  - U-4: the item pane has no accessor of its own. The workspace pushes `primary_branch` and `publication_remote` through `TabContent::share_remotes` (`view/tabs.rs:451-474`, from `view/workspace.rs:411-412`), read from `Navigation::entry(root).summary.configuration` (`model/navigation.rs:220`), into `ItemPane::set_primary_branch` (`view/item.rs:429`), which the header reads (`view/item/header.rs:380`). No desktop code reads `configuration.integration` yet. Ruling 0-2.
  - U-8: the worker retries only `busy` (three times) and asks for a key in the attempt through `DesktopProvider`; every other stop (`unlock_required`, key, host, network) comes back as the finished answer and is handled by Activity's recovery actions. `RepoEnable` does not stop at safe points (`stops_at_safe_points` false, `services/requests.rs:609`; `worker.rs:889-912`): no Give up, no Stop, no stage words. A host stop gets Check host and Retry (the same request ID); no Unlock… is offered for `RepoEnable`, and Retry does not clear a declined key (`view/operations/outcomes.rs:248-252` is Share's only); a `no_selected_key` or network stop shows the library's message and its recovery actions. Ruling 0-3.
  - E-1's five commands absent from `every_intent_builds_its_own_command`: `PollOnce` "poll once", `PollConfigure` "poll configure", `PollPause` "poll pause", `PollResume` "poll resume", `ContextRetire` "context retire" (intents 39 to 43 of `every_intent`, `services/requests_tests.rs:230-237`).
- Step 4, the premise sweep: every `SHARE_MAIN*` and `MAIN_NAME` hit (46) is covered by E-2, and the other patterns' hits by E-1 to E-11 and E-5b, apart from the candidates below; two of E-2's listed files need no edit (`view/lifecycle/confirm_tests.rs:266` and `outcome_canned_tests.rs:499`: "Share main with origin" is a direct step's title built from the preview). Named edits added, under the owner's test-edit approval (Rulings 0-4 and 0-5):
  - E-12 (Tasks 1 and 7): the five callers of `stage_words` in tests (`model/operations_tests.rs:1260`, `view/lifecycle/stages_tests.rs:563` and `698`, `view/operations/check_tests.rs:146`, `view/operations_tests.rs:906`) gain the path argument if `stage_words` takes one; the `(None, "main")` row at `model/operations_tests.rs:1258` reads "the primary branch" (E-2's fallback clause, named here). Additive.
  - E-13 (Task 6c): `model/activity_tests/states_pending.rs:83`'s `lifecycle()` helper gains the verb when `ActivityAction::ResumeLifecycle` carries it (LP3). Additive.
  - E-14 (Tasks 12 and wherever the mode reaches `RequestFacts`): `model/activity_tests/world.rs:76` `repository()` gains `cleanup_offers` (and the mode if the entry carries it); `model/activity_tests/support.rs:52` `facts()` gains a field only if the mode arrives through `RequestFacts`. Additive.
  - E-15 (Task 2): `services/scheduler/reconfigure.rs` `scopes_of_intents` ("Only a removal that went through drops the schedule", about 955) and `services/scheduler_real_tests.rs` `reconfiguration_cancels_and_rearms` ("A removal that went through is the only one that drops a schedule", about 401-408) gain a first-time `RepoSetupCancel` that went through and whose answer's `SetupCancelDto.unregistered` is true as the second case that drops a schedule; each still asserts that no other intent does. Ruling 0-4.
  - E-16 (Task 4, conditional): `view/workspace/add_sheet_tests/returns.rs` `while_adding` (about 352), if R-41's notice changes what it reads. Additive.
  - E-17 (Task 13, conditional): the nine callers of `abandon_offered` (`model/operations_tests.rs`, `scheduler_retire_tests.rs`, `retire_real_tests.rs`) gain an argument only if LP5's process check is passed into it. Additive.
- Step 5, module paths (Appendix B's table is the reference for every task's dispatch): the desktop's test modules are as the plan names them except: `a_chosen_remote_is_selected_after_the_add_succeeds` is `desktop::view::workspace::add_sheet::tests::…`; Task 4's `a_pull_request_add_sends_one_enable`, `a_direct_add_sends_todays_requests` and `a_refused_pull_request_add_says_why` need the workspace's add flow and live in `view/workspace/add_sheet_tests/`, while `the_mode_is_preset_by_the_remote` and `a_configured_folder_shows_its_mode` live in `view/add_repository_tests/share.rs`; header tests are `desktop::view::item::header_tests::…`; the dialog's tests are `desktop::view::lifecycle::<file>::…` (`steps_tests`, `stages_tests`, `outcome_canned_tests`, `interruption_tests`); `polling_schedule_tests` is `desktop::model::polling::tests::schedule::…`; the `scope_of` and LP9 tests are the inline `desktop::services::scheduler::reconfigure::tests::…`; `a_new_branch_record_at_confirmed_stays_unlocked` belongs in `model/lifecycle_lock_tests.rs`. New files: `model/link_actions.rs` with `link_actions_tests.rs`, and `src/desktop/lifecycle_places_tests.rs` declared in `src/desktop/mod.rs` with `#[cfg(all(test, feature = "desktop-test-support"))]`, as the plan says. No test keeps `.agents/skills/` equal to `skills/` (Ruling P-2). CI list: unchanged; the Cycle adds no integration test target, and the desktop's tests run through `--bin manyhands`.
- Ruling 0-1: Fact 12's claim is corrected here and the design is unchanged: the new `RecordClosure` and `ShareBranch` keys sit between `ShareContext` and `MarkClosed` (Part F item 3, R-38), so a pull-request path's `publishing` no longer passes `Merge`, which also fixes today's "Merged into <primary>" in the dialog; Tasks 7 and 8 pin it with a row whose `ShareBranch` is lit and whose outcome names no merge, and Task 11 keeps the cleanup path's `TidyUp` (which is above `Merge`) from making `Reach::of` read the cleanup as integrated — the design's order already settles it, and the risk is only the cleanup's — a cleanup outcome saying "Merged into <primary>", caught by Task 11's outcome rows.
- Ruling 0-2: U-4 is settled as the existing push: the workspace pushes the repository's `integration` mode to the item pane beside `primary_branch` through `TabContent::share_remotes`, added in Task 5 (its first reader, the closing state's words by mode) — the item pane already reads the primary this way, and the mode comes from the same summary — a second path to the summary, at the cost of one more pushed field.
- Ruling 0-3: Task 4's rows for the stops the worker handles are: `busy` (retried by the worker), a host stop (Check host and Retry), and the stops that come back as the finished answer (`unlock_required`, `no_selected_key`, `transport_unavailable`), each giving the sheet's notice the library's message, as R-41 does for a refusal, and Activity's row its recovery actions; no Unlock… or key-clearing Retry is added for `RepoEnable` (outside Part B), and a setup left recorded but not published is K-7's — the design names no new recovery for the add — a person who must find the way on in Activity, as for every other add today.
- Ruling 0-4: E-15 is adopted as an additive edit and not an owner question: the design makes a first-time setup's cancel `gone` (LP7, Part C), the cancel's answer already says whether it unregistered the repository (`SetupCancelDto.unregistered`, `src/repository/mutation/dto.rs:1477-1484`), and each edited assertion keeps its intent, that only a request that unregisters its repository drops its schedule, with the second such request added — the alternative, never `gone`, leaves a dead schedule until the list's next read drops the root — an assertion broadened that the owner may want kept narrow, undone by making the cancel's scope not `gone`.
- Ruling 0-5: E-12 to E-14, E-16 and E-17 are adopted as named edits, each additive; E-16 and E-17 apply only if their condition arises, and the implementer records which — none reverses an intent — none.

## Pre-flight scan (before Task 1)

| Rows | Produces / consumes | Found |
| --- | --- | --- |
| Task 1 against Tasks 2 and 3 | `model/repository_state/words.rs` and `menu.rs`: Task 1 the primary's words and the Share and Update items; Task 2 the setup row's items; Task 3 the checkout sentence | Consistent, sequential, different functions |
| Task 1 against Tasks 2, 4, 9 and 11 | `services/requests.rs`: Task 1 `label` and `label_in`; the others each add an intent with its `label` row and E-1's rows | Consistent: each new intent's label is written in the task that adds it, with the primary's words where it names the primary |
| Task 1 against Task 4 | `model/activity/requests.rs`: Task 1 the `"main"` fallback; Task 4 the refusals' words | Consistent, different functions |
| Task 1 against Task 7 | `model/operations/progress.rs`: Task 1 the fallback; Task 7 `stage_words` | Consistent, different functions |
| Task 1 against Task 12 | `model/activity/states/items.rs`: Task 1 the primary's words; Task 12 `cleanup_offer_rows` | Consistent |
| Task 2 against Task 3 | `services/setup_poll.rs` `Inspected`: Task 2 produces it with the setup's ID and link; Task 3 adds `checkout` | Consistent with the Intermediate commits rule: each field lands with its reader |
| Task 2 against Task 6c | `services/scheduler/reconfigure.rs`: Task 2 `scope_of`'s row for `RepoSetupCancel`; Task 6c `sharing` by the answer's data | Consistent, different functions |
| Task 2 against Tasks 9 and 11 | `services/mod.rs` `JobKind` and `requests/build.rs`: one new intent each | Consistent, sequential |
| Task 4 against Task 2 | `Intent::RepoEnable`'s new fields (Task 4) against the setup link the scheduler reads after an enable (Task 2's `scope_of`) | Consistent: Task 2 reads the registration again after any enable today; Task 4 changes only what the enable sends |
| Task 5 against Tasks 9 and 10 | `view/item/sheet/facts.rs`, `view/item/details.rs`, `view/item/header_tests.rs`: Task 5 the closing state's pill and sentence; Task 9 the header's Withdraw; Task 10 the link and `merged_at` | Consistent, sequential |
| Task 6a against Tasks 6b to 13 | 6a produces the sweep, the tables of Part K's outcomes, Part F item 3's lit steps, Part F item 7's outcomes and the source scan's allow-list; 6b, 6c, 7, 8, 9, 11 and 13 consume them as their test rows | Consistent; the tables are the rows' source, so a row the tables lack is a 6a defect, not an implementer's choice |
| Task 6b against Task 6c | `LifecycleVerb`: 6b produces `Close` and `Promote` with `lifecycle_verb` and `lifecycle_item`; 6c adds `Withdraw` and `Cleanup`, which the rows' commands give | Consistent with the Intermediate commits rule: each variant lands with a producer |
| Task 6c against Tasks 9, 11 and 13 | `model/operations/pending.rs` `LifecycleRow.verb` and `services/resends.rs`: 6c the verb and the rebuild by verb; 9 and 11 the resend's command for their intents; 13 `abandon_offered` and the rows' words | Consistent, sequential |
| Task 7 against Tasks 8, 9 and 11 | `view/lifecycle.rs` `Plan` and `model/activity/lifecycle_lines.rs` `StepKey`: 7 produces `Plan` without `Cleanup`, the two new steps and `steps_by_kind` by verb and mode (no steps for withdraw and cleanup yet); 9 the withdraw's steps; 11 `Plan::Cleanup` and its step | Consistent |
| Task 8 against Tasks 9 and 11 | `setup_pending_has_its_own_words` and `pull_request_outcomes`, `pull_request_titles`: 8 for the verbs that exist; 9 and 11 add their rows | Consistent |
| Tasks 8 to 11 | `view/item/header.rs`: 8 "Approve…"; 9 Withdraw closure…; 10 the Pull request control; 11 Clean up… | Consistent, sequential |
| Task 11 against Task 12 | Task 11's `Plan::Cleanup` and the header's LP6 part; Task 12's Activity offers with LP6's filter and `clean_up_from_activity_opens_the_dialog` | Consistent: Task 12 opens the dialog Task 11 made |
| Task 14 against the Global Constraints | Task 14 Step 3 names "the test that keeps `.agents/skills/` equal to `skills/`, which Task 0 names" | Finding: no such test exists, and the two copies differ today (`diff -rq skills .agents/skills` lists four files and `implementing-a-cycle`). Ruling P-2 |
| Task 6a against the Roles | 6a's files are "the ledger", and only the orchestrator writes the ledger | Finding: Ruling P-1 |
| Each task's own text | Tests named against code named; files created against files touched later | Consistent; the module paths are Step 5's (below) |

- Ruling P-1: Task 6a's sweep and tables are drafted by a read-only agent into the SDD workspace and copied into this ledger verbatim by the orchestrator; the checkpoint review is a separate fresh agent on Opus 5.5, the model Cycle 05 used for its checkpoint — the plan's Roles keep the ledger the orchestrator's — a drafting error is caught by the checkpoint review, and costs a re-draft.
- Ruling P-2: Task 14 Step 3 runs the three named skills tests in `--test cli` (module `skills`); no test keeps `.agents/skills/` equal to `skills/`, so D-6 edits each copy's own sentence where it names Cycle 06, and the ledger records a `grep` of both copies afterwards — the plan's text assumes a test that does not exist — a stale sentence left in one copy, caught by the grep.

## Task 0 status

Task 0 complete: no name changed shape (Fact 12's one changed claim is a statement about today's dialog, Ruling 0-1), no edit reverses an intent, no CI list changes. Execution starts with Task 1.

## Appendix A: Baseline Facts re-check, Task 0 Step 2 (research agent, verbatim)

# Task 0 Step 2: baseline facts check

Worktree `01M87685PKX0TF007VW1MB1RGJ` at `856df69f`. Paths: `D/` is `src/desktop/`, `L/` is `src/repository/`. A line shown is the line where the name is defined or the claim is read.

| Fact | Citation | Current location | Verdict | Note |
| --- | --- | --- | --- | --- |
| 1 | `src/main.rs` line 3 `mod desktop;` | src/main.rs:3 | ok | |
| 1 | `RepositoryService::prepare` (`mutation/confirm.rs` ~311) | L/mutation/confirm.rs:311 | ok | |
| 1 | `execute` (`mutation/execute.rs` ~47) | L/mutation/execute.rs:47 | ok | |
| 1 | `Intent` (`services/requests.rs` ~69) | D/services/requests.rs:69 | ok | `pub(crate) enum Intent` |
| 1 | `Intent::build` (`services/requests/build.rs` ~48) | D/services/requests/build.rs:49 | ok | |
| 1 | `poll_publication_remote` and `poll_setup` (`services/mod.rs` ~335-372) | D/services/mod.rs:340, 366, 372 | ok | |
| 2 | `Intent::confirmed` (`requests.rs` ~357) | D/services/requests.rs:357 | ok | |
| 2 | `confirmed_agrees_with_prepare_for_every_intent` (`requests_tests.rs` ~307) | D/services/requests_tests.rs:307 | ok | asserts `prepared.code != NotConfirmable == intent.confirmed()` |
| 2 | `every_intent` (~35) | D/services/requests_tests.rs:35 | ok | |
| 2 | `Mutation::RepoSetupCancel(RepoSetupCancelInput { root })` (`bind/setup_cancel.rs` ~45) | L/mutation/bind/setup_cancel.rs:45; Mutation variant L/mutation/mod.rs:703 | ok | `Mutation::confirmed` gives a binding (mod.rs:810); no `Intent` variant for it in D/services/requests.rs |
| 2 | `Mutation::TicketWithdrawClosure(TicketWithdrawClosureInput { root, id })` (`bind/lifecycle_verb.rs` ~68) | L/mutation/bind/lifecycle_verb.rs:68; variant mod.rs:721 | ok | confirmed (mod.rs:826); no `Intent` |
| 2 | `Mutation::ContextCleanup(ContextCleanupInput { root, id })` (`bind/cleanup.rs` ~39) | L/mutation/bind/cleanup.rs:39; variant mod.rs:718 | ok | confirmed (mod.rs:829); no `Intent` |
| 2 | `stops_at_safe_points` (`command.rs` ~450-475) | L/mutation/command.rs:450-475 | ok | `TicketWithdrawClosure` and `ContextCleanup` are in the `true` arm |
| 2 | `cancel_parent` (`progress.rs` ~851-873) | L/mutation/progress.rs:851 | ok | handles `TicketWithdrawClosure` and `ContextCleanup` |
| 3 | `SHARE_MAIN` "Share main" (`model/activity/copy.rs` ~83) | D/model/activity/copy.rs:83 | ok | |
| 3 | used by `model/repository_state/menu.rs` ~103 | D/model/repository_state/menu.rs:103 | ok | |
| 3 | Activity's main Share button, `model/activity/states/items.rs` ~126 | D/model/activity/states/items.rs:126 | ok | |
| 3 | `SHARE_MAIN_SET_UP` "Share main…" (`view/sidebar.rs` ~13) | D/view/sidebar.rs:13 | ok | |
| 3 | `Intent::label` "Share main" for `RepoSync` (`requests.rs` ~457) | D/services/requests.rs:457 | ok | `label` fn at 419 |
| 3 | `label_in` (~408) names the primary or "the primary branch" | D/services/requests.rs:408 | ok | uses `primary_name`; `PRIMARY_UNKNOWN` = "the primary branch" (D/model/operations/outcomes.rs:52) |
| 3 | `SHARE_MAIN_SHARES` "Share main shares main." (`words.rs` ~52) | D/model/repository_state/words.rs:52 | ok | |
| 3 | `MAIN_NAME` "main" (`words.rs` ~54) | D/model/repository_state/words.rs:54 | ok | |
| 3 | used about 122 and 150 | words.rs:122, 150 | ok | |
| 3 | used by `model/activity/states.rs` ~114 | D/model/activity/states.rs:114 | ok | |
| 3 | fallback "main" in `model/activity/requests.rs` ~149 | D/model/activity/requests.rs:149 | ok | |
| 3 | fallback "main" in `model/operations/progress.rs` ~147 | D/model/operations/progress.rs:147 | ok | |
| 3 | `DEFAULT_BRANCH` (`view/add_repository.rs` ~89) | D/view/add_repository.rs:89 | ok | = "main" |
| 3 | "Main branch" in `view/add_repository/copy.rs` | D/view/add_repository/copy.rs:66 `MAIN_BRANCH` | ok | |
| 3 | `RepositoryEntry.summary.configuration.primary_branch` read at `view/workspace/activity.rs` ~226 and ~333 | D/view/workspace/activity.rs:226, 333 | ok | |
| 3 | read at `view/tabs.rs` ~459 | D/view/tabs.rs:459 | ok | |
| 3 | read at `model/repository_state.rs` ~463 | D/model/repository_state.rs:463 | ok | |
| 3 | "the library sets it only for a valid configuration" | L/read/dto.rs:200-205 doc | ok | doc: set only when `state` is `valid` |
| 3 | "the four constants appear 46 times in 8 test files" | 46 lines, 49 occurrences, 8 files | ok | files: repository_state_tests.rs, repository_state_tests/{tips,menus}.rs, view/item/share_tests.rs, view/activity_tests/states.rs, view/repositories_tests/menu.rs, settings_sheet_tests/{keyboard,ways}.rs. 46 is by line (49 by occurrence); `\bSHARE_MAIN\b` etc. |
| 3 | "the literal "Share main" in 10 test files" | 10 test files hold `"Share main` as a string prefix; 5 hold exactly `"Share main"`; 20 test files contain the words | ok | 10 holds for `"Share main…` prefix; say which count is meant |
| 4 | `RepositorySummaryDto` (`read/dto.rs` ~119) | L/read/dto.rs:119 | ok | |
| 4 | `configuration: ConfigurationDto` (~206) | L/read/dto.rs:206 | ok | |
| 4 | `integration: Option<String>` filled by the list (`read/admin.rs` ~326) | L/read/admin.rs:326 | ok | `configuration.integration` selected in the list query |
| 4 | `setup: Option<RepositorySetupDto>` (~138) with `id, kind, state, request_id, branch, remote, integration, pull_request` | L/read/dto.rs:138 | ok | eight fields exactly as stated; `integration` is `String`, `pull_request` is `PullRequestDto` |
| 5 | `RepoSyncInput { root }` (`bind/sync.rs` ~112) | L/mutation/bind/sync.rs:112 | ok | |
| 5 | pull-only in a pull-request repository by the registry's state | L/remote/sync.rs:402, 4220 (`pull_only_plan_refusal`); L/mutation/bind/sync.rs:1257, 1294 | ok | not traced to the registry read |
| 5 | `ResultCode::PrimaryHasLocalCommits` (`src/results.rs` ~653) | src/results.rs:653 | ok | |
| 5 | `MutationDataDto::PrimaryLocalCommits(PrimaryLocalCommitsDto { local_commits: Vec<LocalCommitDto { oid, summary }>, complete })` (`mutation/dto.rs` ~2641) | L/mutation/dto.rs:1256 (variant), 2641 (struct), 2613 (`LocalCommitDto`) | ok | struct also has a `r#type` tag field |
| 5 | `classify_sync` (`model/publication.rs` ~377) has no arm for it | D/model/publication.rs:377 | ok | no `PrimaryHasLocalCommits` arm |
| 5 | falls to `SyncOutcome::Failed { code, retry }` (~415) | D/model/publication.rs:415 | ok | `retry` is `TRANSIENT_CODES.contains(&code) \|\| attempt.record != Finished` |
| 5 | `share_said` (`model/activity/requests.rs` ~306) says "Couldn't share {primary}" with the code's message | D/model/activity/requests.rs:306; text D/model/activity/copy.rs:330 | ok | title `Couldn't share {subject}`, description is the failure text |
| 6 | `AddRepositorySheet` (`view/add_repository.rs` ~195) | D/view/add_repository.rs:195 | ok | |
| 6 | "Share changes through" and "Keep on this computer" | D/view/add_repository/copy.rs:77, 79 | ok | |
| 6 | `Share { remote, location, eligible }` (`share.rs` ~61) | D/view/add_repository/share.rs:61 | ok | `location` doc: library redacts it |
| 6 | `submit.rs` (~82) builds `Intent::RepoEnable { root, primary_branch, identity, slug_prefix }` | D/view/add_repository/submit.rs:82 | ok | |
| 6 | `Intent::RepoEnable` (`requests.rs` ~77) | D/services/requests.rs:77 | ok | |
| 6 | `build.rs` (~66-79) → `RepoEnableInput { …, publication_remote: None, integration: None, forge: None }` | D/services/requests/build.rs:66-79 | ok | |
| 6 | `Workspace::send_share` (`view/workspace/add_sheet/share.rs` ~24) sends unconfirmed `Intent::RemoteSelect { root, name }` | D/view/workspace/add_sheet/share.rs:24 | ok | `debug_assert!(!intent.confirmed())`; called from `add_ended` (add_sheet.rs:486) |
| 6 | RemoteSelect built with `integration: None, forge: None` (`build.rs` ~103-108) | D/services/requests/build.rs:103-108 | ok | |
| 6 | `RepoEnableInput` (`bind/repo.rs` ~97-114) takes `publication_remote`, `integration: Option<Integration>`, `forge: Option<ForgeSetting>` | L/mutation/bind/repo.rs:96-114 | ok | |
| 6 | `setup/intent.rs` `for_enable` (~43-57): given mode, else forge default for remote, else direct; refuses PR mode with no remote | L/setup/intent.rs:43-57 | ok | PR-with-no-remote is refused by the serializer validation (doc comment 38-42), not an explicit check in the match |
| 6 | valid configuration: enable registers only; a differing remote, mode or forge is `invalid_input` (`bind/repo.rs` ~896-913) | L/mutation/bind/repo.rs:894-918 (`is_as_requested`), refusal at 1036-1038 | ok | |
| 6 | PR enable publishes its setup branch inside `execute` (`bind/repo.rs` ~1285-1311) | L/mutation/bind/repo.rs:1286-1311 (`call_setup`) | ok | `publish_setup` at 1311 |
| 6 | refusals `remote_primary_missing`, `primary_has_local_commits`, `remote_already_set_up` end the setup unregistered | src/results.rs:653, 657, 659; L/setup/publish.rs:55, 93, 358 | ok | codes exist; "unregistered" not traced (Cycle 02 Contract 4) |
| 6 | `forge.rs` `recognise(remote_url, setting)` (~78) | src/forge.rs:78 | ok | pub |
| 6 | `default_integration(remote_url, setting)` (~102; any setting gives PR mode) | src/forge.rs:102 | ok | PR when `remote_url.is_some()` and `recognise` is `Some`; any setting makes `recognise` `Some` |
| 6 | `ForgeSetting { kind, web_url, pull_request_url }` and `ForgeKind`'s four kinds in `src/canonical.rs` (~106-137) | src/canonical.rs:106-139 | ok | BitbucketCloud, BitbucketDataCenter, Github, Gitlab |
| 6 | `redact_url` (`src/results.rs` ~959, 1013-1041) keeps scheme, user, host, port, path of `ssh://` and scp-like | src/results.rs:959; `redact_scheme_url` 996-1041 | ok | user kept only for `ssh` (`is_ssh`); scp-like returned as written (`None => Some(url.to_owned())`) |
| 6 | `forge::parse` reads it (`src/forge.rs` ~28-60) | src/forge.rs:28-60 | ok | |
| 6 | `view/add_repository_tests/vocabulary.rs` `frame_copy_uses_the_vocabulary` (~293) | D/view/add_repository_tests/vocabulary.rs:293 | ok | |
| 6 | checked against `vocabulary_table.rs` and its `NAMES` (~29) | `NAMES` at D/view/add_repository_tests/vocabulary.rs:29 (not vocabulary_table.rs) | moved | `NAMES` is in `vocabulary.rs`; `vocabulary_table.rs` holds `EXCEPTIONS` |
| 6 | it bans "publish" and its forms and inline literals in `view/add_repository/` | vocabulary.rs:47-50, 199-230, 278 | ok | |
| 7 | `repo list` setup link: "no remote is read, so a link that needs the remote's URL has none" (`read/admin.rs` ~381-394) | L/read/admin.rs:376-394 | ok | comment text matches |
| 7 | `inspect_repository` (`read/admin.rs` ~415) gives full `RepositorySetupDto.pull_request` | L/read/admin.rs:415 | ok | |
| 7 | `Backend::pending_setup` (`services/mod.rs` ~358) calls `inspect_repository`, keeps `PendingSetup { path, remote, current_ssh }` (`setup_poll.rs` ~44) | D/services/mod.rs:358; D/services/setup_poll.rs:44 | ok | |
| 7 | `pending_setup_of` (~67) answers `None` for an unpublished setup and a change on the current remote | D/services/setup_poll.rs:67 | ok | |
| 7 | `services/scheduler/registration.rs` `read` (~159) | D/services/scheduler/registration.rs:159 | ok | calls `backend.pending_setup` at 163 |
| 7 | called from `services/scheduler/entity.rs` (~386) | D/services/scheduler/entity.rs:386 | ok | |
| 7 | each automatic poll (`services/poll.rs` ~119) | D/services/poll.rs:119 | ok | |
| 7 | `RepoSchedule` (`model/polling/state.rs` ~114) | D/model/polling/state.rs:114 | ok | |
| 7 | `Read::NotPolled` forgets the schedule (`entity.rs` ~411-456) | D/services/scheduler/entity.rs:433, 456 (`forget_schedule`) | ok | |
| 8 | `repository_state` (`model/repository_state.rs` ~218) first of `cant_open`, `setup_pending`, `needs_fixing`, `checking`, `locked`, `needs_attention`, `rest`, `unknown` | D/model/repository_state.rs:218-228 | ok | order exact |
| 8 | `setup_pending` (~258) first-time only (`kind` `enable`), comment: a change "leaves its row as it is" | D/model/repository_state.rs:258 | ok | comment at 253-257; "Cycle 06 adds Open pull request page" at 255 |
| 8 | "Waiting for setup to merge" / "Setup not published yet" (`words.rs` ~16-21) | D/model/repository_state/words.rs:14-20 | ok | no action: `RepoState::labelled(.., None, ..)` |
| 8 | `RepoFacts` (~46) has `schedule: Option<&RepoSchedule>` | D/model/repository_state.rs:46, 51 | ok | |
| 8 | `menu_items` (`menu.rs` ~63): sentence, state action, Check now/Retry now, Share main, Open folder, Settings…, Remove from Manyhands… | D/model/repository_state/menu.rs:63 | ok | order matches |
| 8 | remote select with no mode/forge keeps the mode; PR change must keep its remote (`invalid_input` otherwise); equal one is `already_applied` (Cycle 02 Contract 8) | L/setup/change.rs:82-125 (`path_of`); L/mutation/bind/remote.rs:502 | ok | a PR repo that clears the remote answers `invalid_configuration` (checked first), a different remote answers `invalid_input`; Select always names a remote |
| 9 | `inspect_repository` appends `primary_not_checked_out` and `primary_dirty` (`read/admin.rs` ~495-508) | L/read/admin.rs:485-507 | ok | via `checkout_primary` (L/read/pending_setup.rs:52) |
| 9 | codes in `src/results.rs` ~853-856 | src/results.rs:853-856 | ok | |
| 9 | only for a repository whose registry records a publication remote or which has a pending setup | L/read/pending_setup.rs:44-80 | ok | `known_remote_name`+`known_primary_branch`, else setup record |
| 9 | without changing the configuration's state; `repo list` never carries them; no desktop code reads them | L/read/admin.rs:498-499 only; no `ProblemCode::Primary*` under D/ | ok | `PrimaryDirty`/`PrimaryNotCheckedOut` in D/view/lifecycle are `LifecycleBlocker` variants, a different enum |
| 10 | `Lifecycle { Open, Closed }` (`model/tickets.rs` ~186) | D/model/tickets.rs:186 | ok | |
| 10 | `ClosureState::Closing` → `Open` at `tickets.rs` ~243 | D/model/tickets.rs:243 | ok | |
| 10 | same at `model/relations_edit.rs` ~328 | D/model/relations_edit.rs:328 | ok | |
| 10 | same at `model/relationships.rs` ~340 | D/model/relationships.rs:340 | ok | |
| 10 | `DependencyState::Closing` at `relationships.rs` ~102 and ~299 | D/model/relationships.rs:102, 299 | ok | |
| 10 | `ReadinessReasonCode::ClosingDependency` worded as open (`blocked_reasons`, `tickets.rs` ~142-181: "Waits for open ticket") | D/model/tickets.rs:142-181; `OPEN_DEPENDENCY` 130 | ok | shares an arm with `OpenDependency` |
| 10 | `view/item/details.rs` `lifecycle` (~199) tests `== Closed` only | D/view/item/details.rs:199-204 | ok | `Closed` → closed, `_` → open |
| 10 | `view/item/pill.rs` `PillState::Closed` (~61) | D/view/item/pill.rs:61 (variant); chosen at 104 on `state == Closed` | ok | |
| 10 | `model/edit.rs` `edit_offered` (~70) | D/model/edit.rs:70 | ok | `state == Closed` only |
| 10 | `view/item/sheet/facts.rs` `closure` (~66-100) | D/view/item/sheet/facts.rs:70-100 | ok | `state == Closed` only |
| 10 | `NOT_CLOSED` "Not closed. Use Close ticket… to close it." (`view/item/sheet.rs` ~83) | D/view/item/sheet.rs:83 | ok | |
| 10 | `view/item/sheet/fields.rs` (~348) keeps `Some(Lifecycle::Open)` | D/view/item/sheet/fields.rs:348 | ok | |
| 10 | `listed_under` (`model/ticket_view.rs` ~102) lists a closing ticket under Open | D/model/ticket_view.rs:102-107 | ok | comment: "shows a closing ticket as open and never selects it" |
| 10 | Closing arms of the list's footnote and empty text are unreachable | D/model/ticket_view.rs:234; D/view/tickets/filter_bar.rs:93 | ok | `ClosureFilter::Closing` is not in the filter bar's list (filter_bar.rs:48-50) |
| 11 | `lifecycle_action` (`view/item/header.rs` ~134) offers `CLOSE_TICKET` unless the closure is `Closed`, `APPROVE_AND_MERGE` unless a document's context is not active | D/view/item/header.rs:134-155 | ok | the document test also requires the item to have an ID |
| 11 | `lifecycle_button` (~298) enables it when target is ready and no lifecycle is busy | D/view/item/header.rs:298-310 | ok | |
| 11 | a locked item opens the dialog's Held stage | `Phase::Held` D/view/lifecycle.rs:379; `Stage` has no Held (Ask, Running, Waiting, Done, Failed, Stopped; stages.rs:36) | ok | Held is a `Phase` that sits in the Ask stage |
| 11 | `lifecycle_target` (~359) builds `Intent::TicketClose` or `Intent::DocumentPromote` | D/view/item/header.rs:359-385 | ok | |
| 11 | no desktop code reads `ItemDto.pull_request` (`read/dto.rs` ~577), document `merged_at` (~586) or `ClosureDto.merged_at` (~638) except the draft stand-in (`model/drafts/create.rs` ~143, ~150) | L/read/dto.rs:577, 586, 638; D/model/drafts/create.rs:143, 150-151 | ok | only other hit: D/view/confirm.rs:675 reads `forge.pull_request_url` (a `ForgeDto`, not the item's link) |
| 11 | `show_item` gives a document's `merged_at` from the arrival record whatever copy it reads (`read/items.rs` ~1570-1576) | L/read/items.rs:1570-1578 (in `fill_complete_read`, called from `show_item` 2645 and 2806) | ok | |
| 11 | gives `pull_request` for any non-closed ticket with a link row, which a withdraw keeps (`items.rs` ~1558-1568; `closure/lifecycle.rs` ~1014) | L/read/items.rs:1557-1569; L/closure/lifecycle.rs:1014-1015 | ok | comment: "A withdraw gives no link, and keeps the one the item has" |
| 12 | `LifecycleDialog` (`view/lifecycle.rs` ~402) holds `plan: Option<Box<LifecyclePreviewDto>>` (~416) | D/view/lifecycle.rs:402, 416 | ok | |
| 12 | set at confirm only for `PreviewDetailsDto::Lifecycle` (`confirm.rs` ~262-265) | D/view/lifecycle/confirm.rs:262-265 | ok | |
| 12 | `confirm_body` draws steps, paths and Git line only for it (~390) | D/view/lifecycle/confirm.rs:372, 390 | ok | `git_row` at ~469 |
| 12 | `Phase` (`view/lifecycle.rs` ~361) grouped into stages (`stages.rs` ~36) | D/view/lifecycle.rs:361; D/view/lifecycle/stages.rs:36 | ok | six stages |
| 12 | `StepKey`s (`model/activity/lifecycle_lines.rs` ~48): `Save`, `ShareContext`, `MarkClosed`, `Merge`, `SharePrimary`, `TidyUp`, derived `Ord` | D/model/activity/lifecycle_lines.rs:48-56 | ok | |
| 12 | lighting compares: `reached.max` in `confirm.rs` ~337 | D/view/lifecycle/confirm.rs:337 | ok | |
| 12 | `*key < reached` in the running states | D/view/lifecycle/outcome.rs (`running_states`, ~133) | ok | |
| 12 | `steps_by_kind(kind, answer, primary, remote)` (`view/lifecycle/outcome.rs` ~92: Save, Share, Mark as closed, Merge into <primary>, Share <primary>, Tidy up) | D/view/lifecycle/outcome.rs:92-128 | ok | Mark as closed only for tickets; Share <primary> only when not local |
| 12 | called only from `view/lifecycle/running.rs` ~92 | D/view/lifecycle/running.rs:92 | ok | other hit is the `use` at 52 |
| 12 | `stage_step` (~66) lights them by `ProgressStage` | D/view/lifecycle/outcome.rs:71 | ok | |
| 12 | pinned by `view/lifecycle/steps_tests.rs` (~27-85) | D/view/lifecycle/steps_tests.rs:20-85 | ok | |
| 12 | `model/operations/progress.rs` `stage_words` (~139: `recording` "Marking it closed…", `publishing` "Sharing <primary>…") | D/model/operations/progress.rs:139; words at 122, 126-128 (in `stage_text`) | ok | |
| 12 | used by `running.rs` ~188, `model/activity/requests.rs` ~238, `view/operations.rs` `state_label` ~61 | D/view/lifecycle/running.rs:188; D/model/activity/requests.rs:238; D/view/operations.rs:61 (`state_label` 54) | ok | |
| 12 | Activity's promote words "Approving and merging" / "Approved and merged" (`intent_words.rs` ~225-233) | D/model/activity/intent_words.rs:225-229 | ok | |
| 12 | `outcome_lines` and `MadeReady::of` (`made_ready.rs` ~62) read `MutationDataDto::Lifecycle` only | D/model/activity/lifecycle_lines.rs:250; D/view/lifecycle/made_ready.rs:62 | ok | both go through `lifecycle_data` |
| 12 | `Reach::done` (`lifecycle_lines.rs` ~190-205) exhaustive match over `StepKey` | D/model/activity/lifecycle_lines.rs:190-205 | ok | no wildcard |
| 12 | "a pull-request close today shows the direct steps and, on success or `already_closing`, 'Ticket closed' with 'Nothing was merged into <primary>.'" | `not_merged` D/model/activity/lifecycle_lines.rs:39; `Reach::of` 151-180; dialog D/view/lifecycle/running.rs:227, 292 | changed shape | Holds for Activity (`Reach::of(envelope, None)`, requests.rs:332). In the dialog `Reach::of(envelope, self.reached)` is used, and a PR close reports `publishing` (stage_step → `SharePrimary` > `Merge`), so `past(StepKey::Merge)` makes `integrated` true and the lines read `merged(primary)` ("Merged into <primary>"), not "Nothing was merged". With no `publishing` stage seen (already_closing, resume) it holds |
| 12 | generic preview arms `PullRequestClosure`, `PullRequestPromotion`, `ContextCleanup` in `view/confirm.rs` `detail_fields` (~806-825) | D/view/confirm.rs:804-826 | ok | |
| 12 | dialog's `CLOSING` (`view/lifecycle.rs` ~139) separate from the lock's | D/view/lifecycle.rs:139; lock D/view/item/lock.rs:41 | ok | both "Closing…" |
| 13 | shapes have public fields, re-exported (`mutation/mod.rs` ~106-177) | L/mutation/mod.rs:106-177 | ok | each DTO also carries a `r#type` tag field not listed |
| 13 | `PullRequestClosurePreviewDto { root, action, item_id, slug, branch, primary_branch, remote, context_oid, tracking_primary_oid, closure, retired_context, unheld, pull_request }` (`dto.rs` ~2052) | L/mutation/dto.rs:2052 | ok | all 13 fields in that order |
| 13 | `action` is `close`, `withdraw` or `new_branch` | L/mutation/dto.rs:1847-1851 | ok | |
| 13 | `PullRequestClosureMutationDto { action, closure, checkpoint_oid, publication, retired_context, pull_request, blockers }` (~1890) | L/mutation/dto.rs:1890 | ok | |
| 13 | `PullRequestPromotionPreviewDto { item_id, path, branch, primary_branch, remote, context_oid, remote_context_oid, situation, pull_request }` (~2195) | L/mutation/dto.rs:2195 | ok | |
| 13 | `PullRequestPromotionMutationDto { item_id, publication, primary_holds, pull_request, blockers }` (~2104) | L/mutation/dto.rs:2104 | ok | |
| 13 | `ContextCleanupPreviewDto { item_id, kind, slug, branch, primary_branch, remote, context_oid, remote_context_oid, primary_oid, unheld }` (~474) | L/mutation/dto.rs:474 | ok | |
| 13 | `ContextCleanupMutationDto { item_id, kind, operation_id, remote_branch, pending, configuration }` (~545) | L/mutation/dto.rs:545 | ok | |
| 13 | `pending` is the enum `ContextCleanupPending` (~522) | L/mutation/dto.rs:522 | ok | defined by `contract_enum!`; variants cancelled, recovery_required, configuration_changed, busy, poll_yielding |
| 13 | `SetupMutationDto` (~1306, with `pull_request`) | L/mutation/dto.rs:1306 | ok | |
| 13 | `SetupCancelPreviewDto` (~304) | L/mutation/dto.rs:304 | ok | |
| 13 | `SetupCancelDto` (~1477) | L/mutation/dto.rs:1477 | ok | |
| 13 | each mutation DTO has `#[doc(hidden)] from_stored_for_testing` "for the tests of a front end that builds an answer" (~560, 1346, 1423, 1489, 1911, 2017, 2124) | L/mutation/dto.rs:560, 1346, 1423, 1489, 1911, 2017, 2124 | ok | seven, at exactly those lines; doc at 558 |
| 13 | `already_closing` is a success code (`src/results.rs` ~693) | src/results.rs:693 | ok | failure class `None` |
| 13 | its answer carries the data (`bind/lifecycle.rs` ~1126-1134) | L/mutation/bind/lifecycle.rs:1126-1134 | ok | `AlreadyClosing` in the data-bearing list |
| 14 | `RemotePollReport` (`remote/poll.rs` ~1392): operation, completion, times, targets, outcome; no `merged` | L/remote/poll.rs:1392 | ok | |
| 14 | `PollMutationDto` (`dto.rs` ~3073) has `merged` | L/mutation/dto.rs:3073, 3082 | ok | |
| 14 | `merged_of` (`bind/poll.rs` ~364, `pub(crate)`) | L/mutation/bind/poll.rs:364 | ok | |
| 14 | `Disposition` (`model/polling/attempt.rs` ~103) has `Merged` and `Unheld` (~122-123) | D/model/polling/attempt.rs:103, 121-122 | ok | |
| 14 | `poll_convert.rs` `disposition` (~478) and `target_disposition` (~267) map one to one | D/services/poll_convert.rs:478, 267; Merged/Unheld at 498-499, 288-289 | ok | |
| 14 | `AttemptSummary::of` (~206) counts both up to date (~233-237); comment ~170-171 "until Cycle 06" | D/model/polling/attempt.rs:206, 233-237, 169-171 | ok | |
| 14 | retires only `Closed` and `Promoted` from a completed attempt (~238-242) | D/model/polling/attempt.rs:238-242 | ok | requires `completed`, `item_id` and `kind` |
| 14 | `carries_targets` (~197) reads the up-to-date count; read by `unshared_after` (`model/polling.rs` ~352) | D/model/polling/attempt.rs:197; D/model/polling.rs:351-352 | ok | |
| 14 | `model/polling/entry.rs` `text_of` (~209) gives them no words | D/model/polling/entry.rs:209, 224-225 | ok | returns `None` |
| 14 | `model/activity/copy/states.rs` `disposition_sentence` (~185) gives them no words | D/model/activity/copy/states.rs:185, 198-199 | ok | returns `None` |
| 15 | `retire_after` (`services/scheduler/retire_loop.rs` ~177) | D/services/scheduler/retire_loop.rs:176 | ok | |
| 15 | `PollSchedule::retire_offers` (`model/polling.rs` ~720), caller leaves out what the worker holds | D/model/polling.rs:720; D/services/scheduler/retire_loop.rs:128 | ok | doc says the caller leaves those out |
| 15 | `retire_offer_rows` (`model/activity/states/items.rs` ~171) with Retire… | D/model/activity/states/items.rs:171 | ok | |
| 15 | `Workspace::retire_chosen` (`view/operations/retire.rs` ~78) | D/view/operations/retire.rs:78 | ok | |
| 16 | `LifecycleRow::of` (`model/operations/pending.rs` ~105): `Close` or `Promote` rows with `next_action` `Resume` | D/model/operations/pending.rs:105-122 | ok | |
| 16 | rebuilt from `ActivityAction::ResumeLifecycle` (`model/activity/rows.rs` ~279) | D/model/activity/rows.rs:279 | ok | |
| 16 | `abandon_offered` (~249) needs `family == Local` | D/model/operations/pending.rs:249-253 | ok | |
| 16 | `ACTION_WORDS` (`copy/states.rs` ~262; `Close` "Closing", `Promote` "Approving and merging" ~296-297) | D/model/activity/copy/states.rs:263, ~296-297 | ok | |
| 16 | Resume (`view/operations/resume.rs` ~42) reopens `TicketClose`/`DocumentPromote` (~82-85) | D/view/operations/resume.rs:42, 80-85 | ok | |
| 16 | library lists cleanup records as `Close`/`Promote` with `attribution.command` `context cleanup` (`read/status.rs` `cleanup_named` ~583) | L/read/status.rs:583-595; use at 674, 736 | ok | |
| 16 | other records carry their reservation row's command, or null with no row (`status.rs` ~153-191) | L/read/status.rs:157-192 (`remote`) | ok | `unwrap_or_default()` when no row |
| 16 | withdraw reads null before its row, `ticket withdraw-closure` after; a new-branch close reads `ticket close` | not traced | ok | follows from the stored row's `command`; not traced to the writer |
| 16 | cleanup abandoned while its row holds the reservation stays listed with no `next_action` (`status.rs` ~647-653, ~712-716) | L/read/status.rs:651, 713; `resumable` L/promotion/lifecycle.rs:160 | ok | `Abandoned` → not resumable |
| 17 | `pull_request_links` (`discovery.rs` ~2945) | L/discovery.rs:2945 (table), 2967 (migration) | ok | |
| 17 | read only by `pub(super)` per-item functions (`pull_request_links.rs` ~11-86) | L/pull_request_links.rs:11 `link_of`, 38, 70, 86 | ok | other `SELECT`s are in tests and the migration state check |
| 17 | `show_item` (`read/items.rs` ~2602) fills `ItemDto.pull_request`, null for a closed ticket and for a document the primary holds | L/read/items.rs:2602; fill at 1557-1569, `document_link_offered` 1595 | ok | |
| 18 | `cx.write_to_clipboard(ClipboardItem::new_string(..))` (`view/item/details.rs` ~149) | D/view/item/details.rs:149 | ok | |
| 18 | `view/settings/keys/reads.rs` ~64 | D/view/settings/keys/reads.rs:64 | ok | |
| 18 | read back by `cx.read_from_clipboard()` | D/view/item/page_tests.rs:294 and others | ok | |
| 18 | `cx.open_url` (`view/editor.rs` ~242) | D/view/editor.rs:242 | ok | |
| 18 | read back by `cx.opened_url()` (`services/links_tests.rs` ~501) | D/services/links_tests.rs:501 | ok | |
| 19 | `Fixture::create_repository_on(name, primary)` (`test_support/fixtures.rs` ~197) | D/test_support/fixtures.rs:197 | ok | |
| 19 | `commit_ticket` (~463), `commit_closed_ticket` (~415) | fixtures.rs:463, 415 | ok | |
| 19 | every fixture repository is direct | fixtures.rs:197-215, 651 | ok | `RepoCreateInput` has no remote or mode |
| 19 | `DelayingBackend::answer_next_prepare(command, envelope)` (`delaying.rs` ~238) replaces the next prepare's answer after the real one runs | D/test_support/delaying.rs:238 | ok | doc: "still calls the library" |
| 19 | `answer_job(kind, envelope)` (~191) skips the library call | delaying.rs:191 | ok | |
| 19 | `hold_job` (~135-290) holds it | delaying.rs:149 (`hold_job`), 135 (`hold_read`) | ok | range is loose |
| 19 | records job and read kinds, not inputs | delaying.rs | ok | not traced further |
| 19 | shell `requests(cx, predicate)` (`view/harness.rs` ~543) | D/view/harness.rs:543 | ok | |
| 19 | `show_read` (`view/item/header_tests.rs` ~541, private) | D/view/item/header_tests.rs:541 | ok | |
| 19 | `Workspace::apply_repository_list` (`view/workspace/repositories.rs` ~138) | D/view/workspace/repositories.rs:138 | ok | |
| 19 | tests run as `--features desktop-test-support --bin manyhands`, module paths start `desktop::` | Cargo.toml:12 feature `desktop-test-support` | ok | |
| 20 | `model/lifecycle_lock.rs` `UNLOCKED_STEPS = ["confirmed", "context_synchronized"]` (~109) | D/model/lifecycle_lock.rs:109 | ok | |
| 20 | `rows_read` (~168) keeps kind, item, step, operation and time, not the command | D/model/lifecycle_lock.rs:168-185 | ok | `RecordRow { kind, item_id, step, operation_id, updated_at }` |
| 20 | closure record steps (`closure/record.rs` ~37-44) do not tell a new-branch record from a close | L/closure/record.rs:37-44 | ok | `ClosureStep` has no action; the record's `action` is separate |
| 20 | lock words `CLOSING` "Closing…", `MERGING` "Merging…" by kind (`view/item/lock.rs` ~41-57) | D/view/item/lock.rs:41-57 | ok | |
| 20 | pinned in `view/lifecycle/lock_tests.rs` (~43) | D/view/lifecycle/lock_tests.rs:43-44 | ok | |
| 21 | `view/confirm.rs` `confirm` (~187), `confirm_followed` (~200) | D/view/confirm.rs:187, 200 | ok | |
| 21 | serve abandon, repo remove and republish | D/view/workspace/requests.rs:397 (`RepoRemove`), 535 (`OperationAbandon`), 592; D/view/operations/republish.rs:84 (`confirm_followed`) | ok | `confirm_followed` is also used by D/view/item/repair.rs:314 |
| 21 | Add repository enables through `confirm_followed` | D/view/add_repository/submit.rs:102 | ok | |
| 22 | `model/operations.rs` ~318-326: lifecycle answer kept only for `TicketClose`, `DocumentPromote`, or `Lifecycle` data | D/model/operations.rs:319-325 | ok | |
| 22 | `model/operations/lifecycle.rs` ~44-50 (`lifecycle_answered`) takes the item from `Lifecycle` data only; `PullRequestClosureMutationDto` has no `item_id` | D/model/operations/lifecycle.rs:29 (fn), 44-50; L/mutation/dto.rs:1890 | ok | `PullRequestClosureDto` also has no `item_id` |
| 22 | `services/mod.rs` ~1117 (`lifecycle_of`) | D/services/mod.rs:1111 | ok | |
| 22 | `services/mod.rs` ~684-693 (comment chips) | D/services/mod.rs:677-693 | ok | |
| 22 | `services/worker.rs` ~1065 (`in_flight_twin`) | D/services/worker.rs:1051, 1064-1070 | ok | |
| 22 | `view/lifecycle.rs` ~310 and ~338 | D/view/lifecycle.rs:310-311, 338 | ok | |
| 22 | `view/lifecycle/prepare.rs` ~284-289 (`item_id`) | D/view/lifecycle/prepare.rs:286 | ok | |
| 22 | `view/lifecycle/outcome.rs` ~208-214 (`item_of`) | D/view/lifecycle/outcome.rs:208-214 | ok | |
| 22 | `view/lifecycle/repair.rs` ~356-360 | D/view/lifecycle/repair.rs:358 | ok | |
| 22 | `view/lifecycle/resumed.rs` ~41 | D/view/lifecycle/resumed.rs:41 | ok | |
| 22 | `model/activity/requests.rs` ~328; `requests/offers.rs` ~66; `intent_words.rs` ~34-53 | D/model/activity/requests.rs:328; requests/offers.rs:66; intent_words.rs:34-43 | ok | |
| 22 | `services/resends.rs` ~391-405 rebuilt from lock row kind as `TicketClose`/`DocumentPromote` | D/services/resends.rs:391-413 | ok | |
| 22 | refused `request_mismatch` (`mutation/replay.rs` ~143-175) | L/mutation/replay.rs:143-175 | ok | `RequestMismatch` at 170 |
| 22 | `services/created_contexts.rs` ~141-148 | D/services/created_contexts.rs:145-146 | ok | |
| 22 | `view/conflict/entry.rs` ~69 and ~83-86; `submit.rs` ~391-395 | D/view/conflict/entry.rs:69, 83-87; D/view/conflict/submit.rs:393-394 | ok | |
| 22 | `services/scheduler/reconfigure.rs` ~321 (`main: true`) | D/services/scheduler/reconfigure.rs:321-323 | ok | |
| 22 | `RepositoryService::show_request` (`mutation/mod.rs` ~636) public; `RequestDto.command` | L/mutation/mod.rs:636; L/mutation/dto.rs:48-52 | ok | |
| 23 | `ConfirmDialog` `Phase::Answered` holds only a prepare that gave no preview (`view/confirm.rs` ~308-327) | D/view/confirm.rs:308-327 | ok | doc "`prepare` gave no preview" |
| 23 | `apply_prepare` ~436 | D/view/confirm.rs:400 (fn), `Answered` set at 423, 436 | moved | fn starts at 400; ~436 is the `Answered` assignment inside it |
| 23 | `operations_changed` ~549-567 closes the dialog on any finished answer other than one that offers Prepare again | D/view/confirm.rs:540-567 | ok | exception: an answer that offers Prepare again still closes when `refused_again` (`ExternalChange` on a repair intent, confirm.rs:127) |
| 24 | each run starts with `observing` (`mutation/command.rs` ~589) | L/mutation/command.rs:588-603 (`stage`) | ok | promote, close, withdraw, cleanup → `Observing` |
| 24 | `mutation/bind/lifecycle.rs` ~274-304 (`Stages`: a step reports nothing when it does not run) | L/mutation/bind/lifecycle.rs:267-310 | ok | `Recording if closure_exists => return`; context safe points other than fetch, local update, push report nothing |
| 24 | `promotion/run.rs` ~1090-1120, ~1310-1333, ~1816 | L/promotion/run.rs:1085-1125 (`Recording`), 1305-1340 (publication child), 1810-1818 (`ChildStarting`) | ok | |
| 24 | withdraw: no `recording` (`bind/lifecycle.rs` ~298 and ~1998, `lifecycle_verb.rs` ~412) | L/mutation/bind/lifecycle.rs:298, ~1998 (`closure_exists = ..`); L/mutation/bind/lifecycle_verb.rs:412 (`closure: Some(preview.closure())`) | ok | holds if a withdraw preview's closure is `PlannedClosure::Existing`; not traced to the observer (closure/observe.rs) |
| 24 | new-branch close: `recording` then `publishing`, no synchronization, no `cleaning_up` (`closure/new_branch.rs` ~1-13) | L/closure/new_branch.rs:1-13; `context_child` false for `NewBranch` at lifecycle_verb.rs:405-410 | ok | |
| 24 | cleanup: `cleaning_up` only (`promotion/cleanup_run.rs` ~1103) | L/promotion/cleanup_run.rs:1103 | ok | |
| 25 | `PollingBackend` (`test_support/polling.rs`) scripts `pending_setup` per root (`publish_setup` ~299, override ~598-605, falls back to the real call) | D/test_support/polling.rs:299, 598-605 | ok | |
| 25 | used by `services/poll_tests.rs` ~278-382 and `scheduler_entity_tests.rs` ~196-305 | poll_tests.rs:278, 302, 350, 382; scheduler_entity_tests.rs:196, 251, 303 | ok | |
| 25 | consent recorder forwards `pending_setup`, logs `Call::PendingSetup` (~231-233); `POLL` (~297-308), `OFF_THE_WORKER` (~312-323) pin it | D/services/scheduler_consent_tests.rs:231-233, 300-308, 317-326 | ok | |
| 25 | `DelayingBackend` inherits the default | no `pending_setup` in D/test_support/delaying.rs | ok | |
| 26 | `every_intent` asserts `listed.len() == 43` (~244) | D/services/requests_tests.rs:244 | ok | |
| 26 | `every_intent_builds_its_own_command` zips 43 intents with 38 expected commands (~327-370) | requests_tests.rs:327, expected list 330-368 | ok | list counted: 38 |
| 26 | `changes_items_names_the_intents_that_can_change_items` (~418-431) ends in `other => unreachable!` | requests_tests.rs:415-431 | ok | |
| 26 | `syncs_comments_and_resume_stop_at_safe_points_and_saves_do_not` (~506-518) ends in `other => unreachable!` | requests_tests.rs:505-518 | ok | |
| 26 | `labels_are_fixed_text` pins `label(31) == "Share main"` (~499) | requests_tests.rs:488, 499 | ok | |
| 27 | `Intent::label` shown at `view/operations/outcomes.rs` ~130 and ~154 | D/view/operations/outcomes.rs:130, 154 | ok | |
| 27 | `view/quit.rs` ~100 "Finishing {label}" | D/view/quit.rs:100 | ok | |
| 27 | pinned by `model/activity_tests/tables.rs` ~150 | D/model/activity_tests/tables.rs:150-151 | ok | |
| 27 | `model/operations/outcomes_tests.rs` ~105 and ~108 | outcomes_tests.rs:104-109 | ok | |
| 27 | `view/operations/outcomes_route_tests.rs` ~352 | outcomes_route_tests.rs:352 | ok | |
| 27 | failed add leaves sheet open, says nothing: `adds_changed` ends it with no code; `add_ended` returns early when the add did not register (`view/workspace/add_sheet.rs` ~433-484) | D/view/workspace/add_sheet.rs:410 (`adds_changed`), 476 (`add_ended`), early return 482-484 | ok | `done.push((id, None))` for an unregistered end; range starts at 410 |
| 27 | module doc "A success closes the sheet" | D/view/workspace/add_sheet.rs:32 | ok | |
| 27 | only Activity's row says "Couldn't add" | not traced | ok | |
| 27 | `scope_of` (`reconfigure.rs` ~172-201, tested ~880-960) | D/services/scheduler/reconfigure.rs:172; tests 860-960 | ok | |
| 27 | registration reads run when a root is new, at window activation, on Retry, stale policy, clock jump (`entity.rs` ~296-356, ~480-512) | D/services/scheduler/entity.rs:297 (`listed`), 324 (`activated`), 341 (`reread`), 478-512 (`watch_clock`) | ok | |
| 27 | only registration reads are sequence-guarded (`entity.rs` ~400) | D/services/scheduler/entity.rs:398-401 | ok | |
| 27 | `hold_read` holds the next read only (`delaying.rs` ~133-145) | D/test_support/delaying.rs:133-145 | ok | |
| 27 | every finished request reads the list again (`view/workspace/requests.rs` ~178) | D/view/workspace/requests.rs:178 (`load_repositories`) | ok | only after `changed.is_empty()` is false (early return at 143) |
| 27 | `locked_text(lock, kind)` at `view/drafts/row_actions.rs` ~92 and `view/workspace/activity.rs` ~306 | D/view/drafts/row_actions.rs:92; D/view/workspace/activity.rs:306 | ok | defined D/view/item/lock.rs:63 |
| 27 | `lifecycle_data(` (`lifecycle_lines.rs` ~129) read by `view/lifecycle/actions.rs` ~187 and ~212, `running.rs` ~226, `made_ready.rs` ~63 | D/model/activity/lifecycle_lines.rs:129; running.rs:226; made_ready.rs:63; actions.rs:187, 212 | ok | actions.rs:187, 212 |
| 27 | `Envelope.scope.item_id` (`src/results.rs` ~293-295) names the item of a resume that continued a branch record (`bind/resume.rs` ~1675-1683) | src/results.rs:293-295; L/mutation/bind/resume.rs:1673-1681 | ok | |
| 27 | cleanup abandonable at `confirmed` and `remote_deleting`, at `abandoned` only when stranded; `remote_deleted` on is observed (`bridges/abandon.rs` ~1274-1286) | L/bridges/abandon.rs:1275-1291 | ok | |
| 27 | `locks().operations(&key)` (`lifecycle_lock.rs` ~259-268) leaves out rows with no operation ID | D/model/lifecycle_lock.rs:259-268 | ok | |
| 27 | a `Failed` rows read empties the rows (~193), a `Busy` one keeps them | D/model/lifecycle_lock.rs:189, 193-197 | ok | |
| 27 | unpublished first-time setup has no schedule; Check now listed disabled (`menu.rs` ~71-76 and ~89-93) | D/model/repository_state/menu.rs:71-76, 89-93 | ok | `can_check = polling.is_some() && !checking` |
| 27 | first-time `repo setup-cancel` unregisters the repository (`setup_cancel.rs` ~6) | L/mutation/bind/setup_cancel.rs:6 | ok | |
| 27 | `scope_of` gives each reconfiguring intent a `gone` flag (`reconfigure.rs` ~181) | D/services/scheduler/reconfigure.rs:66-68, 172, 181 | ok | the flag is on `Scope::Repository` and is true only for `RepoRemove` (`gone && matches!(intent, RepoRemove)`) |


## Summary

Counts by verdict (rows): ok 244, moved 2, changed shape 1, missing 0.

`changed shape`:

- Fact 12, "a pull-request close today shows ... 'Nothing was merged into <primary>.'": true for Activity's description (`Reach::of(envelope, None)`), but the dialog passes `self.reached`, and a PR close's `publishing` stage maps to `StepKey::SharePrimary`, which is greater than `Merge`, so `past(Merge)` makes `integrated` true and the dialog's outcome line reads "Merged into <primary>" instead. Holds only when no `publishing` stage was seen (an `already_closing` answer, a resume).

`moved`:

- Fact 6, `NAMES` (about 29): it is in `view/add_repository_tests/vocabulary.rs:29`, not in `vocabulary_table.rs` (that file holds `EXCEPTIONS`).
- Fact 23, `apply_prepare` (about 436): the function starts at `view/confirm.rs:400`; line 436 is its `Phase::Answered` assignment.

`missing`: none.

Notes that are `ok` but worth knowing:

- Fact 3: "46 times in 8 test files" holds by line (49 by occurrence); "Share main" in 10 test files holds for the `"Share main` string prefix (20 test files contain the words, 5 hold exactly `"Share main"`).
- Fact 8: a pull-request repository that clears its remote through remote select answers `invalid_configuration` (checked first), not `invalid_input`; only a different remote answers `invalid_input`.
- Fact 23: a finished answer that offers Prepare again still closes the dialog for `refused_again` (`ExternalChange` on a repair intent).
- Fact 27: the `gone` flag on `Scope::Repository` is true only for `RepoRemove`.
- Fact 11: Held is a `Phase`, inside the Ask stage, not one of the six stages.

## Appendix B: Unverified, premise sweep and module paths, Task 0 Steps 3 to 5 (research agent, verbatim)

# Task 0 Steps 3 To 5: Unverified, Premise Sweep, Module Paths

Read-only research at ticket-worktree HEAD `856df69f`. Paths are under `src/desktop/` unless they start with `src/`, `tests/` or `.github/`. Module paths are computed by following every `mod` declaration and `#[path]` attribute from `src/desktop/mod.rs` (755 files resolved, none left over).

## U-4

Answer: the item pane has no accessor of its own. The only path to its repository's summary is `Navigation::entry(&self, key: &str) -> Option<&RepositoryEntry>` (`model/navigation.rs:220`), whose `RepositoryEntry.summary` is the `RepositorySummaryDto`, so `entry.summary.configuration.{primary_branch, integration, publication_remote}`. The workspace owns the `Navigation` and reads it as `self.navigation().entry(root)` (`view/create.rs:214-217`, `view/workspace/activity_facts.rs:30-34`, `view/workspace/activity.rs:226` and `:333`, `view/tabs.rs:459`).

How the item header reaches it today: it does not read it; the workspace pushes two of its fields into each pane. `Workspace::new` subscribes `observe_self(|this, cx| this.content.tabs.share_remotes(&this.navigation, cx))` (`view/workspace.rs:411-412`); `TabContent::share_remotes` (`view/tabs.rs:451-474`) reads `entry.summary.configuration.publication_remote` (`:457`) and `.primary_branch` (`:459`) for every open tab and calls `ItemPane::set_publication_remote` and `ItemPane::set_primary_branch` (`view/item.rs:429-434`, fields at `:224-228`, getter `primary_branch()` at `:423`). The header reads it at `view/item/header.rs:379-380` (`heading.primary = self.primary_branch()`), and `view/item/review.rs:102` and `view/item/lock.rs:219` read it the same way.

Gap for this Cycle: the mode is not pushed. No production desktop code reads `configuration.integration` (grep of `\.integration` outside tests finds only `setup.integration` in `view/confirm.rs:669` and the library previews' `details.integration` in `view/lifecycle/confirm.rs:135,187`). The closest path is a third pushed field beside `primary_branch` in `share_remotes` (`view/tabs.rs:459-470`) with a setter and getter on `ItemPane` (`view/item.rs:228,423-434`); `configuration.integration` is `Option<String>` (`read/dto.rs` about 206, filled by `repo list`, `read/admin.rs` about 326), so a pane whose repository is not listed keeps `None`, which the design reads as direct (R-2). `lifecycle_action` (`view/item/header.rs:134`) takes only `(kind, item)` and is not called by any test directly, so adding the mode and primary there breaks no test.

## U-8

Answer: the worker has no key, host or network handling of its own beyond the three automatic `busy` retries; a `RepoEnable` that publishes its setup branch is not treated like the other publishing requests, and every stop comes back as the finished answer that the person handles.

What the worker does (`services/worker.rs`): `run` makes one `SessionCredentials` over a `DesktopProvider` (`:1142-1147`), tells the provider the attempt and lane (`:1161-1166`), and `execute` (`:1244`) calls `RepositoryService::execute` with it (`:1287-1306`). A key's passphrase is asked inside the attempt: `DesktopProvider` blocks the worker thread and sends the UI a `PromptRequest` (`services/prompts.rs:1-35`); a user-lane job prompts, a background job never does (`:26-31`); Not now answers `Cancelled`, which the library reports as `unlock_required`, and marks the key declined for the session (`prompts.rs:17-24`). The only automatic retry is `busy`: 100, 200 and 400 ms (`services/mod.rs:81-85`), in the job's own lane, and never for an attempt that carried a secret (`worker.rs:1308-1325`). No other code is retried by the worker: `unlock_required`, `no_selected_key`, `key_*`, `host_approval_required`, `host_replacement_required`, `transport_unavailable` and `remote_unavailable` finish the request.

Which stops ask the person, for `RepoEnable`: the Add sheet submits it through the generic `confirm` as a user job (`view/confirm.rs:484`); any finished answer other than Prepare again closes the confirmation (`view/confirm.rs:540-567`, `offers_prepare_again` at `:165-172`). The Add sheet keeps the add pending while the answer carries a `request.retry` or `request.prepare` recovery action and ends it as not added otherwise (`view/workspace/add_sheet.rs:425-460`). Activity's row then shows the answer's own recovery actions (`view/workspace/activity_facts.rs:36-40,76-98`; `recovery_step` in `model/operations/recovery.rs:175-236`; `recovery_control` `:257-281`): a host stop gets `host.approve` or `host.replace`, which open Settings > Hosts on the host (`CheckHost`, `view/workspace/requests.rs:610-612`), and a retry runs `worker.retry(id, None)` (`view/workspace/requests.rs:597-599`), which queues the same request under its own request ID so the library resumes the recorded setup. The library's pull-request enable answers a transport stop after recording as `SetupOutcome::Recorded { stop, authority }`: the stop's code, `host_action` recovery for the authority, partial, request owed (`src/repository/mutation/bind/repo.rs:1960-1980`); its publish runs through the same session (`:1305`).

Not handled (record against K-7): (a) no key stop has a control: `recovery_control` has no key or unlock action, and the `Unlock…` offer with `clear_declined_for` exists only for share outcomes (`view/operations/outcomes.rs:248-252`), comments (`view/item/posting.rs:353,363`, `view/item/composer/place/actions.rs:113`), the lifecycle dialog (`view/lifecycle/actions.rs:107`) and the scheduler's attention (`services/scheduler/attention.rs:222-238`), so a `RepoEnable` answered `unlock_required` after Not now offers a Retry that does not clear the declined mark and answers `unlock_required` again without prompting; (b) `KEY_CODES`, `HOST_CODES` and `TRANSIENT_CODES` (`model/publication.rs:481-499`) classify shares only, so a `RepoEnable` stopped at `no_selected_key` or a network code shows only the library's message and whatever recovery actions the library lists.

Is `RepoEnable` treated like other publishing requests: no. `stops_at_safe_points` is false for it (`services/requests.rs:594-611`, `RepoEnable` at `:609`), so: no record state kept after an attempt (`worker.rs:1339-1343`), no Give up (`can_be_given_up`, `services/requests.rs:646`), no Stop once accepted (`WorkerHandle::cancel`, `worker.rs:889-912`: an accepted job is cancelled only when it stops at safe points), no busy-holder naming (`RESERVING_CODES` and `busy_holder` need `stops_at_safe_points`, `model/operations/outcomes.rs:138-175`), no stage words (`model/operations/progress.rs:35`, "No stage words"), and no share classification (`share_result` is `None`, so Activity uses the recoveries branch, `activity_facts.rs:36-40`). A pull-request add running its publish is therefore uncancellable once accepted and shows no stage. After an `ok` the worker queues a background `IndexRefresh` of the registered root (`worker.rs:1350-1366`, `onboarded_root` `services/requests.rs:518-523`); a pull-request enable answers `ok` with its setup published (`bind/repo.rs:1945-1957`).

## E-1's five commands

`every_intent` (`services/requests_tests.rs:35`) lists 43 intents (asserted at `:244`); `every_intent_builds_its_own_command` (`:327`) zips them with 38 expected commands (`:330-370`, last `"item republish"`), so the last five intents of `every_intent` are never checked. They are `Intent::PollOnce` (`:230`), `Intent::PollConfigure` (`:231`), `Intent::PollPause` (`:235`), `Intent::PollResume` (`:236`) and `Intent::ContextRetire` (`:237`), whose library commands are `poll once`, `poll configure`, `poll pause`, `poll resume` and `context retire` (`src/repository/mutation/command.rs:83,80,81,82,75`; built at `services/requests/build.rs:115-125,251`). Their `variant` numbers are 38 to 42 (`requests_tests.rs:288-292`). E-1 appends them to the expected list in that order, then the three new intents.

## Premise sweep

Scope: 393 test files (`*_tests.rs`, `*_tests/`, `test_support/`) plus the three inline `mod tests` blocks (`services/scheduler/reconfigure.rs:432`, `registration.rs:218`, `reconcile.rs:135`); no pattern appears in a `#[cfg(test)]` item of a production file. "No edit" means the hit still compiles and passes under this Cycle's design.

| Pattern | Hit | Test | Needs edit? | Covered by | Note |
| --- | --- | --- | --- | --- | --- |
| `SHARE_MAIN`, `SHARE_MAIN_SET_UP` | `model/repository_state_tests/menus.rs:58-278` (23 hits) | `menus()` table feeding `menu_items_follow_the_state` | yes | E-2 | constants become functions of the fixture's primary |
| `SHARE_MAIN`, `SHARE_MAIN_SHARES` | `model/repository_state_tests.rs:20` (import) | none | yes | E-2 | import follows the constants |
| `SHARE_MAIN_SHARES` | `model/repository_state_tests/tips.rs:281,288` | `tips` | yes | E-2 | the sentence is built for the fixture's primary |
| `SHARE_MAIN` | `view/activity_tests/states.rs:10,103` | `states` | yes | E-2 | line 110 is only an assertion message |
| `SHARE_MAIN`, `SHARE_MAIN_SET_UP` | `view/item/share_tests.rs:55,295,298,306,328,337,339,580,659,836,837` (11) | `share_main_in_the_repository_detail_submits_repo_sync`, `share_main_without_a_remote_reads_share_main_and_opens_remotes`, `an_accepted_share_offers_stop_and_stopping_signals_it`, `a_stopped_share_says_what_completed_and_offers_share`, `share_opens_remotes_on_its_own_repository_after_another` | yes | E-2 | menu words by fixture primary |
| `SHARE_MAIN`, `SHARE_MAIN_SET_UP` | `view/repositories_tests/menu.rs:46,287,407` | `journey` | yes | E-2 | line 404 is a comment |
| `SHARE_MAIN_SET_UP` | `view/workspace/settings_sheet_tests/keyboard.rs:36,149` | `repository_menu` | yes | E-2 | |
| `SHARE_MAIN` | `view/workspace/settings_sheet_tests/ways.rs:22,283` | `share_main` | yes | E-2 | |
| `MAIN_NAME` | no test hit | none | no edit | none | only production uses it (`model/repository_state/words.rs`, `model/activity/states.rs`); the "46 times in 8 files" count is all `SHARE_MAIN*` (23+1+2+2+11+3+2+2 = 46, matching E-2's list) |
| `"Share main` | `services/requests_tests.rs:499` | `labels_are_fixed_text` | yes | E-2 | `label(31)` reads "Share the primary branch" |
| `"Share main` | `model/activity_tests/states_items.rs:298` (206 is a comment) | `unshared` | yes | E-2 | Activity's main Share button |
| `"Share main` | `view/operations/outcomes_route_tests.rs:352` | `show_it_focuses_the_entry_of_the_possible_holder` | yes | E-2 | the row's text comes from the real `RepoSync` label, which becomes `label_in` |
| `"Share main` (and `May be waiting for Share main`) | `model/activity_tests/tables.rs:150-151` | `request_copy_table` family | no edit needed | E-2 lists it | the string is input data to a Busy row; no code under test computes it |
| `"Share main` | `model/operations/outcomes_tests.rs:104,105,108,109` | `busy_may_name_an_accepted_holder_of_this_session` | no edit needed | E-2 lists it | `may_be_waiting_for` takes any label; nothing here calls `Intent::label` |
| `"Share main` | `view/lifecycle/confirm_tests.rs:266`, `view/lifecycle/outcome_canned_tests.rs:499` | `a_remote_preview_shares_with_origin`, `cleanup_refused_is_failed_with_retry` | no edit needed | E-2 lists them | "Share main with origin" is the direct lifecycle step title built from the preview's `primary_branch`, unchanged for direct paths |
| `"Share main` | `view/conflict/copy_tests.rs:63` | `close_and_resolve_copy_uses_the_vocabulary` | no edit | E-2 lists it | `share_main("main")` is already a function of the primary and Part A does not touch it |
| `"Share main` | `view/activity_tests/states.rs:110`, `view/item/share_tests.rs:303` | assertion messages | no edit | none | message text only |
| `"Share main` | `model/repository_state_tests/menus.rs:216,261,271`, `model/repository_state_tests.rs:185`, `view/activity_tests.rs:302`, `view/activity_tests/states.rs:45,81`, `view/conflict/entry_tests.rs:218,279`, `view/item/share_tests.rs:1,6,287,307,331,823`, `view/lifecycle_tests.rs:201`, `view/operations/outcomes_route_tests.rs:209`, `view/operations/outcomes_tests.rs:529,581`, `view/repositories_tests/menu.rs:282,404`, `view/workspace/settings_sheet_tests/keyboard.rs:140`, `ways.rs:251,284`, `model/publication_tests.rs:966`, `view/lifecycle/confirm_tests.rs:204` | comments and case labels | no edit | none | prose only |
| `Lifecycle::Open` | `model/relations_edit_tests.rs:68` | `candidate` (helper) | no edit | none | an open candidate stays `Open` |
| `Lifecycle::Open` | `model/relationships_tests.rs:144,153,159` | `each_group_names_its_tickets_from_the_librarys_rows` | no edit | none | rows are `DependencyState::Open`; no closing fixture |
| `Lifecycle::Open`, `ClosureState::Closing` | `model/tickets_tests.rs:137,139,150` | `rows_are_made_from_the_librarys_entries` | no edit | none | a test-local match over `ClosureState`; its `Closing` arm panics "no fixture ticket is closing" and stays true; line 150 is a ticket whose status text says closed but whose closure is open |
| `DependencyState::Closing`, `ClosingDependency` | no test hit | none | no edit | none | U-6: nothing pins the closing-as-open arms |
| `Disposition::Merged`, `Disposition::Unheld` | `model/activity_tests/states_copy.rs:87,88,99,100` | `state_copy_table` | yes | E-4 | |
| `Disposition::Merged`, `Disposition::Unheld` | `services/poll_convert_tests.rs:342,343,427,428` | `check_now_attempt_reads_the_report` and the automatic-poll table | no edit | none | the one-to-one mapping is unchanged |
| `up_to_date` | `model/polling_schedule_tests.rs:52,73,81` | `attempt_summary_counts` | yes | E-3 | counts 4 become 2 for the completed attempt; the other two attempts keep 4; the comment at `:45` changes |
| `carries_targets` | no test hit | none | no edit | none | read only by `unshared_after` |
| `Intent::RepoEnable {` | `services/requests_tests.rs:44` (literal), `:251` (`{ .. }`) | `every_intent`, `variant` | yes | E-1 | |
| `Intent::RepoEnable {` | `model/activity_tests/intents.rs:38`, `services/scheduler_real_tests.rs:377` | `intent`, `reconfiguration_cancels_and_rearms` | yes | E-1 | the two literals E-1 names |
| `Intent::RepoEnable {` | `view/add_repository_tests/enablement.rs:222`, `view/add_repository_tests/keyboard.rs:272`, `view/add_repository_tests.rs:199`, `view/keyboard_tests/settings.rs:73`, `view/workspace/add_sheet_tests/support.rs:380` | `adding`, `add`, `enables`, `add_an_existing_repository_by_keyboard`, `enables` | no edit | none | all are `matches!(.., Intent::RepoEnable { .. })`; `add_an_existing_repository_by_keyboard` adds a folder with no remote, so no mode control appears, and `tab_to` scans to `add-submit` |
| `pending_setup`, `Call::PendingSetup` | `services/scheduler_consent_tests.rs:26,29,41,231-233,297,303,312,317` | `polling_consent` (consts `POLL` `:300`, `OFF_THE_WORKER` `:314`) | yes | E-8 | `POLL` is unchanged, `OFF_THE_WORKER` gains `Inspected` |
| `pending_setup` | `services/setup_poll_tests.rs:149` | `a_published_setup_takes_the_poll_its_kind_and_remote_say` | no edit | none | `pending_setup_of` is unchanged |
| `pending_setup` | `test_support/polling.rs:36,152,598,605` | `PollingBackend` | yes (additive) | E-11 | gains an `Inspected` script beside it |
| `publish_setup` | `services/poll_tests.rs:278,302,350,382`, `services/scheduler_entity_tests.rs:196,251,303`, `test_support/polling.rs:34,152,299` | `a_published_setup_takes_the_setup_poll_path`, `a_published_setup_on_another_remote_is_polled_on_the_setup_path` | no edit | E-11 (support) | the script is unchanged; the new `inspected` falls back to the real call, which answers `None` for a fake root |
| `stage_step` | `view/lifecycle/steps_tests.rs:7,27-36,42,76,85` | `each_stage_lights_its_step`, `a_remote_run_shares_its_copy_then_main`, `an_already_contained_merge_is_done_once_a_later_stage_comes`, `an_existing_closure_is_marked_once_integrating_comes` | yes | E-9 | the direct rows keep their expectations |
| `stage_words` | `model/operations_tests.rs:15,1260` | `stages_are_shown` | yes if the signature gains the path; the `(None, "main")` row changes anyway | E-2's general clause (not enumerated) for the fallback; candidate E-12 for the call | the table pins `Merging into main…` for an unknown primary; Part A's fallback reads "the primary branch" |
| `stage_words` | `view/lifecycle/stages_tests.rs:54,563,698` | `steps_show_their_state_and_progress` | yes if the signature gains the path | candidate E-12 | explicit `Some("main")`, so the text is unchanged |
| `stage_words` | `view/operations/check_tests.rs:16,146`, `view/operations_tests.rs:906` | `a_running_check_now_reads_its_stage_words`, `state_label_shows_stages` | yes if the signature gains the path | candidate E-12 | `Writing` and a `None`-primary comparison against the same function; text unchanged |
| `steps_by_kind` | no test hit | none | no edit | none | called only from `view/lifecycle/running.rs:92`; resumed-dialog tests run on real fixtures, whose list gives mode `direct` |
| `dialog.plan` | `view/lifecycle/stages_tests.rs:492` | `own_notes` | yes | E-10 | reads `Plan::Direct` |
| `LifecycleRow` | no test hit | none | no edit | none | but see candidate E-13 (`ActivityAction::ResumeLifecycle` literal) |
| `abandon_offered` | `model/operations_tests.rs:15,527,539,552,562,614,948,1081`, `services/scheduler_retire_tests.rs:605,647`, `view/operations/retire_real_tests.rs:381,557` | `resume_is_offered_for_a_local_operation_and_a_synchronization`, `resume_is_offered_for_a_local_context_sync`, `a_lifecycle_row_is_not_a_synchronization`, `retirement_resume_needs_an_entry_or_only_a_hand_off`, `retire_resume_resends_original`, `quit_during_retirement_pending` | no edit if the one-argument signature stays; candidate E-17 if it gains a parameter | none | `:948` pins that a remote Close or Promote row (no command) is never abandoned, which LP5 keeps |
| `ACTION_WORDS` | no test hit | none | no edit | none | `model/activity_tests/states_copy.rs:140-141` and `states_pending.rs:305,317,331` pin the direct words through the table |
| `"Approving and merging"` | `model/activity_tests/states_copy.rs:140` | `state_copy_table` | no edit | none | `(OperationAction::Promote, "Approving and merging")` is the direct word; Part J keeps `ACTION_WORDS` for direct repositories (see also the curly-quoted `Approving and merging “Plan”` at `tables.rs:48` and `states_pending.rs:317`, direct, unchanged) |

## Candidate edits E-12 onwards

Nothing here removes an assertion; E-15 is the one that weakens a stated invariant and needs the owner's word before its task.

- **E-12** (additive if the signature changes; the `(None, "main")` row is E-2's general clause, not a new edit): `stage_words(stage, primary)` is pinned by five call sites, so U-6's "no test beyond E-1 to E-11 pins `stage_words`" does not hold. If Task 7 gives it a path or mode parameter, they gain the argument: `model/operations_tests.rs:1260` (`stages_are_shown`), `view/lifecycle/stages_tests.rs:563,698` (`steps_show_their_state_and_progress`), `view/operations/check_tests.rs:146` (`a_running_check_now_reads_its_stage_words`) and `view/operations_tests.rs:906` (`state_label_shows_stages`). Keeping `stage_words` for the direct words and adding a path-taking sibling avoids the edit. Separately, `stages_are_shown` pins the unknown-primary fallback as "main" (`for (primary, name) in [(None, "main"), ...]`, `:1258`); under Part A it reads "the primary branch", an expected-text change that E-2's clause covers but does not name.
- **E-13** (additive, compile-driven): `model/activity_tests/states_pending.rs:83` `lifecycle(kind)` builds `Act::ResumeLifecycle { root, kind, item, operation }` as a full literal; LP3 and Task 6c add the row's verb to `ActivityAction::ResumeLifecycle` (`model/activity/rows.rs:279`), so the helper gains `verb` (Close for a ticket, Promote for a document, as the rows' fixtures carry no command). The other uses are `{ .. }` patterns (`view/activity_tests/narrow.rs:315`, `view/operations/resume_tests.rs:231`, `view/lifecycle/interruption_tests.rs:350`) and need nothing.
- **E-14** (additive, compile-driven): `model/activity_tests/world.rs:76-88` `repository()` builds `RepositoryInput` (`model/activity/states/repositories.rs:28-48`) as a full literal; Task 12's `cleanup_offers` field and, if the mode reaches Activity through it, a mode field are added there. `model/activity_tests/support.rs:52` `facts()` builds `RequestFacts` (`model/activity/requests.rs:35-55`) as a full literal and needs the same if the mode or the pull-request path arrives through `RequestFacts` rather than `Names` (built once, `model/activity/requests.rs:147`).
- **E-15 (weakens a stated invariant; owner's word needed before Task 2)**: E-5b calls the `RepoSetupCancel` row additive, but design Part C item 1 makes a first-time setup's cancel `gone`, and two assertions say only a removal is gone: `services/scheduler/reconfigure.rs` `scopes_of_intents` (`:895-960`, its tail asserts `scope_of(&RepoRemove, true)` is `repo(true)` under the comment "Only a removal that went through drops the schedule" at `:955`) and `services/scheduler_real_tests.rs` `reconfiguration_cancels_and_rearms` (`:299`; the `kind` match at `:395`, the comment "A removal that went through is the only one that drops a schedule" at `:401` over `assert_eq!(kind == "removal", name == "RepoRemove", "{name}")`, then `assert_eq!(run.len(), 4)` at `:408`). `scope_of` is given `gone` for any success (`reconfigure.rs:387-388`) and keeps it only for `RepoRemove` (`:181`); a `RepoSetupCancel` that keeps it makes the real-test row a "removal" and breaks the first assertion. Either the cancel's `gone` is decided from the answer (a first-time setup's `SetupCancelDto`, not from `scope_of`'s `gone` parameter), leaving both assertions as they are, or both assertions name `RepoSetupCancel` beside `RepoRemove`, which loosens "only RepoRemove". The first keeps E-5b additive and is the recommended reading.
- **E-16** (possible, no edit expected): `view/workspace/add_sheet_tests/returns.rs` `while_adding` (`:352`, canned `InternalError` answer) asserts focus and the button's state after a failed add; R-41's notice appears for the refusal codes the design names, so it should not move focus. If the notice is shown for any refusal, the test's "no further move" row must still hold; check it when Task 4 lands. Not an edit unless it fails.
- **E-17** (conditional, additive): if LP5's "not queued or running in this process" is passed into `abandon_offered` (`model/operations/pending.rs:249`) rather than checked by its caller, the call sites in `model/operations_tests.rs:527,539,552,562,614,948,1081`, `services/scheduler_retire_tests.rs:647` and `view/operations/retire_real_tests.rs:557` gain the argument; none changes an assertion.

Considered and not candidates: `view/item/sheet/fields_tests.rs:741,817,840` and `view/item/sheet_tests.rs:410` pin `NOT_CLOSED` for open tickets, which Part E keeps (only a closing ticket gets the new sentence); `view/add_repository_tests/*` and `view/workspace/add_sheet_tests/*` use the `example.invalid` host, which `forge::recognise` does not know, so the mode presets to Directly and their direct requests are unchanged (the forge fields appear for them and nothing asserts their absence); `view/lifecycle/*` tests that run without a preview run on fixtures whose list gives mode `direct` (only `view/repositories_tests.rs` applies a canned list), so LP8's "no steps when nothing is known" does not reach them; consent, real and entity tests count `remote_reads()` (for example `scheduler_real_tests.rs` about `:418-424`), which stay valid only if `PollingBackend`'s `inspected` does not bump that counter (E-11 note); `DelayingBackend` and the recorder inherit or forward `Backend::inspected` (`test_support/delaying.rs:291`, `services/scheduler_consent_tests.rs:159`).

## Module paths

Rules read from the source: `src/desktop/mod.rs` and `model/mod.rs` and `view/mod.rs` are `mod.rs` files, so `mod x;` there resolves beside them. Test files are attached with `#[path = "x_tests.rs"] mod tests;` (gating `#[cfg(test)]` for model and services, `#[cfg(all(test, feature = "desktop-test-support"))]` for most view tests), so their module is `<parent>::tests`. A file in a `*_tests/` directory is declared by `#[path = "<dir>/<file>.rs"] mod <file>;` in its parent tests file and its module is `<parent tests module>::<file>`. Exceptions to remember: header tests are `desktop::view::item::header_tests` (declared `#[path = "item/header_tests.rs"] mod header_tests;`, `view/item.rs:591-592`), not `...::tests`; lifecycle dialog tests are `desktop::view::lifecycle::<file>` (for example `stages_tests`, `steps_tests`, `outcome_canned_tests`), except `view/lifecycle_tests.rs` which is `desktop::view::lifecycle::tests`.

| Task | Test | Plan's path | Confirmed path | Note |
| --- | --- | --- | --- | --- |
| 1 | `primary_words_name_the_configured_primary` | `model/repository_state_tests/` | new test: add `model/repository_state_tests/primary.rs`, declared in `model/repository_state_tests.rs` as `#[path = "repository_state_tests/primary.rs"] mod primary;`, giving `desktop::model::repository_state::tests::primary::primary_words_name_the_configured_primary` (or put it in `menus.rs`: `...::tests::menus::...`) | the plan names a directory only; the module is `repository_state::tests`, not `repository_state_tests` |
| 1 | `activity_names_the_configured_primary` | `model/activity_tests/` | new test in an existing file, for example `states_repos.rs`: `desktop::model::activity::tests::states::repos::activity_names_the_configured_primary` | `activity_tests` is `desktop::model::activity::tests`, and the `states_*` files are `...::tests::states::<x>` |
| 1 | `primary_has_local_commits_lists_the_commits` | `model/publication_tests.rs` | `desktop::model::publication::tests::primary_has_local_commits_lists_the_commits` | file exists, declared in `model/publication.rs` |
| 2 | `link_actions_follow_the_url` | `desktop::model::link_actions::tests::link_actions_follow_the_url` | new file: declare `pub(crate) mod link_actions;` in `model/mod.rs`, and in `model/link_actions.rs` `#[cfg(all(test, feature = "desktop-test-support"))] #[path = "link_actions_tests.rs"] mod tests;`; path matches the plan | `model/mod.rs` is a `mod.rs` file |
| 2 | `a_pending_setup_offers_its_link_and_cancel` | `model/repository_state_tests/` | new test, as above: `desktop::model::repository_state::tests::<file>::a_pending_setup_offers_its_link_and_cancel` | existing `setup(kind, state)` helper is in `model/repository_state_tests.rs:413`, so a test in the parent file is `desktop::model::repository_state::tests::a_pending_setup_offers_its_link_and_cancel` |
| 2 | `the_scheduler_keeps_the_setup_link` | `services/` | new test: host it in `services/scheduler_entity_tests.rs`: `desktop::services::scheduler::entity_tests::the_scheduler_keeps_the_setup_link` | the file already drives `PollingBackend::publish_setup` (`:196-305`); `services/poll_tests.rs` would be `desktop::services::poll::tests` |
| 2 | `cancel_setup_submits_repo_setup_cancel`, `open_pull_request_page_opens_the_url`, `copy_link_copies_it` | not named | new tests: host them in `view/repositories_tests/menu.rs`: `desktop::view::repositories::tests::menu::<name>` | the repository menu's journeys live there |
| 2 | `menu_items_follow_the_state`, `a_setup_pending_repository_reads_waiting_not_needs_fixing` (E-5) | model/repository_state_tests.rs | `desktop::model::repository_state::tests::menu_items_follow_the_state` (`:188`) and `...::tests::a_setup_pending_repository_reads_waiting_not_needs_fixing` (`:437`) | the table is in `menus.rs` but the test fn is in the parent file |
| 2 | `scopes_of_intents` (E-5b) | "`scope_of` test" | `desktop::services::scheduler::reconfigure::tests::scopes_of_intents` | inline `#[cfg(test)] mod tests {` at `reconfigure.rs:431-432` |
| 2 | `reconfiguration_cancels_and_rearms` (E-5b) | `services/scheduler_real_tests.rs` | `desktop::services::scheduler::real_tests::reconfiguration_cancels_and_rearms` | the module is `real_tests`, a child of `scheduler` |
| 2 | `polling_consent` (E-8) | `services/scheduler_consent_tests.rs` | `desktop::services::scheduler::consent_tests::polling_consent` | |
| 2, 4 | `confirmed_agrees_with_prepare_for_every_intent`, `every_intent_builds_its_own_command`, `changes_items_names_the_intents_that_can_change_items`, `syncs_comments_and_resume_stop_at_safe_points_and_saves_do_not` | `services/requests_tests.rs` | `desktop::services::requests::tests::<name>` | `:307,327,415,505` |
| 3 | `the_row_warns_when_the_root_is_off_the_primary` | `model/repository_state_tests/` | new test: `desktop::model::repository_state::tests::states::the_row_warns_when_the_root_is_off_the_primary` if added to the existing `states.rs`, or a new file declared as above | |
| 3 | `the_scheduler_keeps_the_checkout_problem` | `services/` | as `the_scheduler_keeps_the_setup_link`: `desktop::services::scheduler::entity_tests::the_scheduler_keeps_the_checkout_problem` | |
| 3 | `each_state_and_its_precedence` | `model/repository_state_tests.rs` | `desktop::model::repository_state::tests::each_state_and_its_precedence` | `:107` |
| 4 | `the_mode_is_preset_by_the_remote`, `a_configured_folder_shows_its_mode` | `view/add_repository_tests/` | new tests: `desktop::view::add_repository::tests::share::<name>` (host `share.rs`, which holds the `SSH` remote and the share row) | the sheet-only tests |
| 4 | `a_pull_request_add_sends_one_enable`, `a_direct_add_sends_todays_requests`, `a_refused_pull_request_add_says_why` | `view/add_repository_tests/` | these need the Workspace's add flow (`send_share`, `add_ended`, pending adds, Activity's row), which `view/add_repository_tests/` does not drive; host them in `view/workspace/add_sheet_tests/share.rs` (`desktop::view::workspace::add_sheet::tests::share::<name>`) and the refusal in `returns.rs` or `share_attempts.rs` | correction of host, not of the module rule |
| 4 | `a_chosen_remote_is_selected_after_the_add_succeeds` | named for Step 3's run | `desktop::view::workspace::add_sheet::tests::a_chosen_remote_is_selected_after_the_add_succeeds` | `view/workspace/add_sheet_tests.rs:224`; not under `add_repository::tests` |
| 4 | `frame_copy_uses_the_vocabulary` (E-6) | `view/add_repository_tests/vocabulary.rs` | `desktop::view::add_repository::tests::vocabulary::frame_copy_uses_the_vocabulary` | `vocabulary_table.rs` is `...::tests::vocabulary::table` |
| 4 | `add_and_create_by_keyboard` (E-7) | `view/add_repository_tests/keyboard.rs` | `desktop::view::add_repository::tests::keyboard::add_and_create_by_keyboard` | `:490` |
| 5 | `a_closing_ticket_reads_closing` | `model/tickets_tests.rs` | `desktop::model::tickets::tests::a_closing_ticket_reads_closing` | new test in an existing file |
| 5 | `a_closing_dependency_reads_closing` | `model/relationships_tests.rs` | `desktop::model::relationships::tests::a_closing_dependency_reads_closing` | |
| 5 | `the_closing_ticket_s_pill_and_facts` | `view/item/header_tests.rs` | `desktop::view::item::header_tests::the_closing_ticket_s_pill_and_facts` | module is `header_tests`, not `tests` |
| 6b | `lp1_every_lifecycle_answer_is_kept` | `desktop::model::operations::tests::lp1_every_lifecycle_answer_is_kept` | confirmed: `model/operations.rs:692-693` `#[path = "operations_tests.rs"] mod tests;` | new test in `model/operations_tests.rs` |
| 6b | `lp2_every_place_knows_a_lifecycle`, `no_lifecycle_match_outside_the_ledger` | `desktop::lifecycle_places_tests::<name>` | new file `src/desktop/lifecycle_places_tests.rs`, declared in `src/desktop/mod.rs` as `#[cfg(all(test, feature = "desktop-test-support"))] mod lifecycle_places_tests;` (no `#[path]`: `mod.rs` resolves it beside itself, as `mod_tests` at `mod.rs:370` does); path matches the plan | `desktop::mod_tests` already exists |
| 6c | `lp3_rows_carry_their_verb` | `model/operations_tests.rs` | `desktop::model::operations::tests::lp3_rows_carry_their_verb` | |
| 6c | `lp3_a_resend_is_rebuilt_from_the_row_s_verb`, `a_resumes_answer_sends_the_named_request_or_nothing` | `services/resends_tests.rs` | `desktop::services::resends::tests::<name>` | the existing test is at `:299` |
| 6c | `lp4_lock_words_follow_the_verb` | `model/lifecycle_lock_tests.rs` | `desktop::model::lifecycle_lock::tests::lp4_lock_words_follow_the_verb` | `model/lifecycle_lock.rs:310-311`; the plan's "at the tab, the drafts row and the workspace's Activity" are view layers, so those rows belong in `view/lifecycle/lock_tests.rs` (`desktop::view::lifecycle::lock_tests`) and `view/lifecycle/lock_restart_tests.rs` |
| 6c | `lp9_a_published_lifecycle_records_what_it_shared` | `services/scheduler/reconfigure.rs`'s tests | `desktop::services::scheduler::reconfigure::tests::lp9_a_published_lifecycle_records_what_it_shared` | inline module, `:431-432` |
| 7 | `pull_request_steps_light_in_order`, `a_direct_close_keeps_its_steps` | `view/lifecycle/` | `desktop::view::lifecycle::steps_tests::<name>` (the file E-9 edits; `#[cfg(test)] #[path = "lifecycle/steps_tests.rs"] mod steps_tests;`, `view/lifecycle.rs:634-636`) | no `tests` segment |
| 7 | `pull_request_stage_words` | `view/lifecycle/` | `desktop::view::lifecycle::stages_tests::pull_request_stage_words` or `...::steps_tests::...` | `stages_tests` is `desktop::view::lifecycle::stages_tests` |
| 7 | `lp8_a_run_without_its_preview_takes_its_path` | `view/lifecycle/` | `desktop::view::lifecycle::interruption_tests::lp8_a_run_without_its_preview_takes_its_path` (resumed runs) or `...::stages_tests::...` | |
| 8 | `pull_request_outcomes`, `pull_request_failures` | `view/lifecycle/` | `desktop::view::lifecycle::outcome_canned_tests::<name>` (canned answers) | `outcome_canned_tests` is declared directly under `view/lifecycle.rs` |
| 8 | `pull_request_titles`, `setup_pending_has_its_own_words` | `view/lifecycle/` | `desktop::view::lifecycle::stages_tests::<name>` | E-10's file |
| 8, 9, 10, 11 | `approve_reads_approve_in_a_pull_request_repository`, `a_closing_ticket_offers_withdraw_by_mode`, `withdraw_submits_ticket_withdraw_closure`, `a_withdraw_end_to_end`, `the_header_offers_the_item_s_link`, `merged_at_is_shown_where_known`, `the_header_offers_clean_up`, `clean_up_submits_context_cleanup`, `a_cleanup_end_to_end` | `view/item/header_tests.rs` | `desktop::view::item::header_tests::<name>` | `show_read` is private to that file |
| 12 | `cleanup_targets_are_summarized`, `attempt_summary_counts` (E-3) | `model/polling_schedule_tests.rs` | `desktop::model::polling::tests::schedule::<name>` | the file is the `schedule` child of `polling::tests`; E-3's test is at `:10` |
| 12 | `cleanup_offers_follow_the_last_attempt` | `model/polling_tests.rs` | `desktop::model::polling::tests::cleanup_offers_follow_the_last_attempt` | |
| 12 | `cleanup_offers_leave_out_what_lp6_names`, `cleanup_offer_words` | `model/activity_tests/` | new tests in an existing file, for example `states_items.rs` (`desktop::model::activity::tests::states::items::<name>`) beside `unshared` and `retire` | |
| 12 | `state_copy_table` (E-4) | `model/activity_tests/states_copy.rs` | `desktop::model::activity::tests::states::copy::state_copy_table` | `:19` |
| 12 | `clean_up_from_activity_opens_the_dialog` | not named | new test: `desktop::view::activity::tests::<file>::clean_up_from_activity_opens_the_dialog` (for example `states.rs`, whose module is `state_cases`, so `...::tests::state_cases::...`) | `view/activity_tests/*` modules carry non-file names (`state_cases`, `pending_cases`, `drawn_cases`, `refused_cases`) |
| 13 | `lifecycle_rows_say_their_verb_and_offer_its_actions`, `a_new_branch_record_at_confirmed_stays_unlocked` | `model/operations_tests.rs` | `desktop::model::operations::tests::lifecycle_rows_say_their_verb_and_offer_its_actions`; the unlocked test is a lock rule, so `model/lifecycle_lock_tests.rs`: `desktop::model::lifecycle_lock::tests::a_new_branch_record_at_confirmed_stays_unlocked` | the plan names no file for the unlocked test; `UNLOCKED_STEPS` and `step_locks` are in `lifecycle_lock.rs`, so its host is `model/lifecycle_lock_tests.rs` |
| 13 | `resume_opens_the_verb_s_dialog` | not named | new test: `desktop::view::operations::resume::tests::resume_opens_the_verb_s_dialog` (`view/operations/resume_tests.rs`) | |
| 14 | `skills_are_well_formed`, `skill_links_stay_inside_the_set_and_resolve`, `skill_commands_are_catalogued` | `--test cli`, module `skills` | confirmed: `tests/cli.rs:94` `mod skills;`, `tests/cli/skills.rs:134,165,215`; run as `cargo test --test cli skills::<name> -- --exact` | exists |
| 14 | the test that keeps `.agents/skills/` equal to `skills/` | "which Task 0 names" | none exists: no test, script or workflow references `.agents`, and the two trees already differ (`diff -rq skills .agents/skills`: `.agents/skills` alone holds `implementing-a-cycle`, `planning-a-cycle` and `review-cycle-docs`; `skills/` alone holds `README.md`; `manyhands-finding-work`, `manyhands-overview` (`SKILL.md`, `references/cli-conventions.md`), `manyhands-polling-and-index`, `manyhands-recovery` and `manyhands-tickets` differ) | Task 14 step 3 cannot run it; D-6 edits both trees by hand, and `manyhands-polling-and-index/SKILL.md` already differs between them, so edit each tree's own text |

## CI list

This Cycle adds no integration test target: every new test is a unit test of the `manyhands` binary (`--features desktop-test-support --bin manyhands`, `build.yml:129`, which runs the whole binary's tests without a list), including the new `src/desktop/lifecycle_places_tests.rs` and `src/desktop/model/link_actions_tests.rs`, which are modules of that binary; Task 14's skill edits are covered by the existing `--test cli` (in `build.yml:117` and in AGENTS.md's fast tier) and add no `tests/*.rs` file. So `.github/workflows/build.yml`'s test list (line 117) and AGENTS.md's fast-tier list do not change. One constraint from the same workflow: the desktop release lint (`build.yml:125-126`, `cargo clippy --features desktop --bin manyhands -D warnings`, not `--all-features`) fails on test-support items that leak into release code, so every item added for tests only (`PollingBackend` script, `from_stored_for_testing` uses, a test-only accessor) must be `#[cfg(test)]`-gated.
