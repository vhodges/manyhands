---
id: 01MAYPZM6GP51S94NKMP0AMQJW
title: 'Giving up a pending synchronization conflict: design'
manyhands_managed: true
manyhands_kind: document
---
# Giving up a pending synchronization conflict: design

Status: draft for the owner's review, 2026-12-28. Tickets: `01M4H33R34Z7C7EEKTY1ZCT950`, "Let the user abandon a pending synchronization conflict", and `01M8EAKJPNER2P0G9MS8V6187N` (vh-zn1fd), "A pending synchronization conflict is stranded for good once a changed configuration is registered", planned together (owner, 2026-12-27). Read against main at 2262560d5.

## Intent

When a synchronization stops on a conflict, the only way forward today is to finish that exact merge. A person who cannot or will not (they aborted it, the other side's change is wrong, the conflict is simply in the way) has no way to give it up, and until it is finished the whole repository is held. After a configuration change is registered, even finishing it is refused, and the only exit is `repo remove` and enabling the repository again. This change gives the person a safe way to give a conflict up, which works whatever the configuration did, and lets a conflict whose own target did not change still be resolved after a configuration change.

## How it works today

- **Where a conflict comes from.** The one place a synchronization installs a conflicted merge is `src/repository/remote/sync.rs` about 4050-4083: it installs the merge (`artifacts::install_conflict`, `src/repository/integration/artifacts.rs` 232), records the merge metadata digests (`record_synchronization_merge_metadata`), sets the step to `conflict_pending` with a digest of the index's conflict entries (`conflict_digest`, `sync.rs` about 2984), and moves the operation row to `interrupted` with no outcome. HEAD stays at the local parent. `item sync`, `comment add`'s publication, `repo sync` (in the main checkout) and the child synchronizations of a direct promote and of a pull-request promote or close can leave one. The factory never does: its synchronizations refuse divergence and a conflict parks the ticket.
- **What it holds.** `has_pending_conflict` (`state.rs` about 5459-5468) looks only at the step's phase, repository-wide. While a step is `conflict_pending`: every new synchronization answers `busy` (and names no blocker, since the row is not active: `reservation.rs` about 1829-1837, `mutation/outcome.rs` about 1367-1440); an updating poll answers `recovery_required`; restarts of other operations answer `recovery_required`; promote, close and cleanup prepares and retirement refuse; authoring in the conflicted context and `context sync-local` of any item refuse. A conflict in the main checkout also leaves `MERGE_HEAD` in the shared Git directory, so every context's synchronization fails its first check.
- **The ways out.** `conflict resolve` (the caller supplies each path's full text) and an outside repair (the person commits the exact two-parent merge, then resumes). Nothing gives up: `request cancel` leaves the conflict (`reservation.rs` about 764-774; pinned by `sync_tests.rs` `cancellation_with_a_pending_conflict_is_a_recoverable_stop`), `operation abandon` refuses any row whose latest window has a step not `applied` (`retains_promotion_child`, `reservation.rs` about 604-620), and the desktop's conflict sheet has no Give up. (The desktop's R-24 only refuses its Stop for a running resolve call; it is no rule against giving a conflict up.)
- **After `git merge --abort`.** `conflict show` answers `repair_refused` / `external_repair`. The first resume takes the row (`reconciling`, a new epoch), fails `exact_resolution_merge_metadata` (`sync.rs` about 2962-2980) and answers `recovery_required`, and nothing puts the row back to `interrupted`, so it lists as `reconciling` with no next action and becomes the named holder of later `busy` answers, while the step stays `conflict_pending`.
- **Generations.** A registration that sees a changed plan or endpoints (`configure_known`, `state.rs` about 2947-3043) moves the configuration generation and fences active rows. A conflict row is already `interrupted`, so it stays on its old generation, and every way back to it refuses an older generation: `restart_synchronization_guarded` (`reservation.rs` about 3411-3416), `reacquire_synchronization_conflict_in_window` (about 2879, and a target mismatch at about 2873), `owned_record` (about 368-369). Nothing moves a row to a newer generation: the generation is written only at insert (`state.rs` about 6840). Triggers: every synchronization, comment publication, lifecycle child and resolution continuation registers before it reserves (`sync.rs` about 6849-6854); a poll whose plan cannot be read fences before its conflict check (`poll.rs` about 1922-1938); `key select` and `key clear` fence every configured repository at once (`invalidate_key_selection`, `state.rs` about 3047-3068); `remote select` configures at once (`repository.rs` about 4592-4610). The stranding is pinned as a known limit by `tests/mutation_remote/c5_cancel.rs` (`assert_stuck_under_a_new_generation`, about 1491-1509) and recorded as Wave 06 Cycle 04's K-16.

## Goals

1. A person can give up a pending conflict, from the CLI and the desktop (owner, 2026-12-27).
2. Manyhands puts the worktree back itself, at the item's last commit, only when every path the merge wrote is still exactly as it wrote it; otherwise it refuses and names the paths that differ, so it never discards the person's work (owner, 2026-12-27).
3. Giving up closes the conflict for good: its step leaves `conflict_pending`, its row ends, its request is released, and the repository is no longer held.
4. Giving up works whatever the configuration did: it never talks to the remote, so the generation does not bar it.
5. A conflict whose own target is unchanged under a new configuration can still be resolved and resumed: it is carried into the new generation (owner, 2026-12-27).
6. A `busy` or a refusal caused by a pending conflict says so and offers the way on, and `operation list` shows a conflict as a conflict.
7. A promote or close whose conflict is given up is not ended: it keeps its record and waits, as one whose child was cancelled waits today, and continuing it meets the conflict again. Nothing already merged into local main is undone (owner, 2026-12-28).

## Non-goals

- Narrowing the hold so a conflict holds only its own item. That is vh-cegpm (`01M7TEA2SHGY8RFY28VTX2E1T0`).
- Local synchronization conflicts (`context sync-local`, `context resolve-local`): their records, verbs and abandon are separate (`src/repository/local_sync/control.rs` about 223-265) and are not changed here.
- Refusing or warning at `remote select`, `key select` or an edit of the configuration while a conflict is pending: with goals 4 and 5 a pending conflict always has a way out.
- Making the item's divergence go away. After giving up, the item's local and shared copies still differ, and its next synchronization meets the same conflict, with one exception that is today's behaviour: a conflict merging main into the item's branch (a lifecycle child's primary stage), which `item sync` and `repo sync` pass over and publish past (`publish_past_primary_conflict`, `src/repository/mutation/bind/sync.rs` about 164-167).

## Anti-goals

- Never discard a person's edits, staged or unstaged, or any file the merge did not write.
- Never touch the remote, and never reset a branch: HEAD is already the local parent, and giving up moves no reference.
- Never take a row another live process holds (the liveness check `operation abandon` uses, `bridges/abandon.rs` about 682-705 and 874-887).
- Never carry a conflict into a new generation whose target differs from the conflict's: a conflict fetched from one server is never resolved and pushed to another.

## Approaches

The owner chose A on 2026-12-27, and chose that Manyhands undoes its own merge (rather than requiring the person to run `git merge --abort` first) the same day. On 2026-12-28 the owner chose that a given-up conflict's promote or close waits rather than ends (goal 7), and that the give-up is recorded in a new table beside the step rather than as a new step phase ("Recording the give-up", below).

- **A. A new verb, `conflict abandon` (chosen).** It sits beside `conflict show` and `conflict resolve`, takes the same IDs `conflict show` takes, and is prepared and confirmed. `operation abandon` keeps its contract that it touches no file, Git state or remote, and the choice matches the owner's for vh-2twr9 (a factory verb rather than widening `operation abandon`). Its cost: a new verb in the catalog, the CLI contract and the skills.
- **B. Widen `operation abandon`.** No new verb, and it already has prepare, confirm, liveness and attribution; but for this one kind of row it would change the worktree, breaking its "touches nothing" contract, and it would have to reach promote and close records, which it refuses today.
- **Dropped: a give-up choice inside `conflict resolve`.** Resolve commits and publishes; a mode that does neither would muddy what it means.

## The design

### `conflict abandon`

```sh
manyhands-cli --json --non-interactive conflict abandon --repo <root> --id <ID> --prepare
manyhands-cli --json --non-interactive conflict abandon --repo <root> --id <ID> --confirm <CONFIRMATION_ID> --request-id <REQUEST_ID>
```

- **`--id`** takes what `conflict show` takes: the synchronization's operation ID, or the promotion's, closure's or comment's whose child it is (`conflict_read.rs` about 434-460). No input file.
- **The preview** (`--prepare`) names the conflict (operation, item, target branch, worktree), lists each path the merge wrote with whether it is conflicted, and its effects, in order: `worktree_restored` (absent when the worktree is already clean), `conflict_closed`, and, when the conflict belongs to a promote or a close, `parent_waiting`, naming the parent and how to continue it (below; the effect names are my call). It says what stays: the item's commits, including any commit an earlier stage of the same synchronization made and did not publish (a lifecycle child's context stage can move the branch by a fast-forward or a "Merge remote context" commit before its second stage stops, `sync.rs` about 3766-4019), the shared copy, and a comment that waits to be published. It reads only local state.
- **A refusal** answers `blocked` with the reason and, where there is one, the paths, and changes nothing:
  - `worktree_changed`: a path the merge wrote differs from what it wrote, or another path of the worktree or the index is changed. The paths are listed. The way on: finish the resolution (`conflict resolve`) or put the files back yourself.
  - `resolution_in_progress`: the step is `resolution_prepared` or `commit_prepared`, so a resolution was already written, and it can still proceed (its generation is current or carried, below). The way on: send that `conflict resolve` again, or resume. When it cannot proceed (the target changed, or the configuration cannot be read), the refusal says to commit or abort the merge with Git and give the conflict up then, which the "clean worktree" row below accepts.
  - `busy`: a live process holds the row (the blocker named, as vh-vsfbp names one).
  - `not_a_conflict`: no pending conflict is reached from the ID (the existing `conflict show` lookup answers decide which codes; the builder maps them).
- **The confirm**, under the repository lease and the row's liveness check, does in one guarded sequence:
  1. Proves again what the preview proved, and refuses as above if anything changed since.
  2. Puts the worktree and the index back at HEAD for the paths the merge wrote, and removes the merge state (`MERGE_HEAD`, `MERGE_MSG`, `MERGE_MODE`), as `git merge --abort` would; no reference moves.
  3. Retires the operation's recorded merge metadata by the proven-ownership rule the outside repair already uses (`sync.rs` about 3405-3466).
  4. Records the step as given up, in the new table ("Recording the give-up", below; the step keeps its phase), ends the row `cancelled`, and releases its request, as `operation abandon` does for a stale synchronization (`reservation.rs` about 1070-1106).
  5. Leaves the parent, when there is one, waiting (below), and indexes the conflict's context.
- **The answer** is `ok`, exit 0, with what was done; sending the same request again answers the stored answer. Human output says the conflict is given up, the worktree is back at the item's last commit, and the item's next sync will meet the same conflict.

### Which states it accepts

| The conflict's state | What `conflict abandon` does |
| --- | --- |
| `conflict_pending`, worktree as the merge left it | restores and closes |
| any step from `conflict_pending` to `commit_prepared`, with no merge state and a clean worktree and index, whatever HEAD is (the person ran `git merge --abort`, or finished the merge with Git and committed, or reset) | closes, touching no file (my call: it changes nothing on disk, so HEAD need not be the local parent; this is the way out of every case below that Manyhands itself cannot take) |
| `conflict_pending`, the row `reconciling` with no live holder (a resume after `git merge --abort`) | as the row above; the row is taken as abandon takes a stale row |
| `applying` with the conflict installed but not recorded (a process lost between install and record) | first proves and records it as a restart does (`sync.rs` about 3324-3386), then as `conflict_pending` |
| `resolution_prepared`, `commit_prepared`, merge state present | refuses, `resolution_in_progress` (its way on depends on whether the resolution can still proceed, above) |
| a path differs, or other changes in the worktree | refuses, `worktree_changed`, naming the paths |
| any generation | as above: giving up never reaches the remote |

A resume after `git merge --abort` also stops leaving the row `reconciling` (my call): it puts the row back to `interrupted` with a stored detail, as vh-fkhp3 did for a stopped inspection (`interrupt_stopped_synchronization`, `sync.rs` about 6686-6698), saying the merge was aborted and to give the conflict up with `conflict abandon`. (A configuration fence already puts such a row back to `interrupted`, with outcome `configuration_required`, `state.rs` about 2966; the conflict's own `failure_code`, below, takes precedence over that outcome in what the reads show.)

### The proof that a path is untouched

Today's records prove the merge state (the three merge metadata digests) and the index's conflict entries (`conflict_digest`), not the content of the files in the worktree, which is what a person edits. For each path the merge wrote, the give-up must prove that the worktree file and the index entry are what the install wrote, and that no other path of the worktree or index is changed (the install required a clean worktree, so any other change is the person's).

How is the builder's, within this: either record each written path's worktree and index digests when the conflict is installed (a new record in the same transaction as the merge metadata), or recompute at give-up what the install wrote, by merging the local parent and the incoming commit again with the same options in memory and comparing. A conflict installed by a build without the new record (one pending when this ships) must still be givable up: by the recomputation, or, if that cannot prove it, by the refusal, after which the person can run `git merge --abort` and give up through the "already aborted" row. Merge attributes and drivers can make a recomputation differ from the install; the design accepts a refusal in that case.

### The parent: promote, close, comment

- **A comment's publication.** The comment stays saved on the item's branch. Its own request cannot publish it again: the comment's binding pins the child synchronization's ID (`src/repository/comment_publication.rs` about 753-756), and a `cancelled` row answers `Interrupted` to every resend (`sync.rs` about 9366-9377). So the comment's publication ends as a publication whose synchronization was cancelled ends (the builder confirms that ending, so that `operation list` shows nothing stale), and the item's next `item sync` publishes the comment with the branch once the divergence is resolved (my call: no re-arming of the binding). The preview and the skills say so.
- **A promote's or a close's child, direct or pull-request, at either stage** (owner, 2026-12-28). The parent is not ended. It waits as a promote or close whose child a `request cancel` stopped waits today: "its record stays, and the same request submitted again continues it" (`src/results.rs` about 437-442; a direct promote sets `Pub::Cancelled` and `PublicationPending`, `src/repository/promotion/run.rs` about 2396-2401). Continuing it starts its child again, which meets the conflict again until the divergence is resolved. No new ending is added: the endings that exist (`superseded` for a direct record, `abandoned` for a pull-request record) stay what they are. Once the give-up is recorded, `retains_promotion_child` (`reservation.rs` about 604-620) no longer counts the step as the child's, so the parent's continuation and any ending it has today are not refused on its account.
- **A primary child after integration.** When the conflict is the publication of local main after the item was merged into it, giving up restores the main checkout's worktree and leaves local main as it is, with the item merged; the promote or close waits at its publication, and continuing it publishes main again.
- **A close that had already written its closure commit** (a pull-request close, or a direct one interrupted after its checkpoint) leaves the ticket `closing` on its branch, and its close waits as above; `ticket withdraw-closure` takes the closure back where it does today. The preview says so.
- **`repo sync`'s conflict in the main checkout.** The same rules, in the root checkout. Once given up, the shared `MERGE_HEAD` is gone and the contexts' synchronizations pass their first check again.

### Recording the give-up

The step keeps its phase, `conflict_pending`, and a new table records that it was given up: the step, the request and the time (owner, 2026-12-28). A new phase would need the steps table rebuilt, since its phases are a CHECK constraint (`state.rs` about 1233) and its columns are validated exactly at every start (`validate_merge_evidence_schema`, about 1718-1816), so an older build would then refuse the whole registry, every repository at once. That validation names the objects it checks and ignores others, so a new table leaves an older build working; such a build reads the given-up step as pending and holds that one repository's synchronizations until it is upgraded, which is the accepted cost.

- Every reader of a `conflict_pending` step treats one with a give-up record as finished: `has_pending_conflict` (`state.rs` about 5459-5468), `retains_promotion_child`, the conflict lookups behind `conflict show`, `conflict resolve` and resume, `operation list`'s and the desktop's pending rows, and the audits. The builder finds every one (a `git grep` for the phase and for `IntegrationStepPhase::ConflictPending`) and routes them through one query.
- The table is added by a migration that creates it and changes no table an older build validates. The same rule holds for any other new state this design adds, the carry's record below included.
- The builder checks what an older build does with a `cancelled` row whose step is still `conflict_pending`, a state no build makes today, and says so: the design expects it to read the repository as held and nothing worse.

### Carrying a conflict into a new generation

The generation is deliberately immutable evidence: a trigger refuses any update of a row's `configuration_generation` (`remote_operation_target_immutable`, `state.rs` about 1191-1193), windows, steps, resolution attempts and identity confirmations carry it immutably (about 1318-1321, 1362), `audit_merge_evidence` requires them to equal the row's on every read (about 5354, 5429-5436), and the trigger SQL is checked exactly at every start (about 1718-1816). So the row is never rewritten. Carrying means accepting (my call): a conflict row of an older generation is accepted by its own `conflict resolve`, its resume and its resolution's continuation, keeping its own generation and all its evidence, when no fence since its generation forgot anything. The fence already decides that: `forgets` (`state.rs` about 2750-2771) is true for a change of the publication remote's name, of the primary branch, or of the endpoint digest (a fetch or push URL), and false for `key select` and `key clear`, which change credentials only; and "a fence that forgets nothing carries the evidence into the new generation" for the observation batches already (about 2966-2984). That is exactly the owner's "target unchanged", and it needs no endpoint digest on the row, which records none.

- The repository records, at each fence, the generation of its last forgetting fence (polls' fences included), in a new table, under the rule in "Recording the give-up". A conflict row whose generation is at or after it is accepted; one before it is not.
- Each guard that refuses an older generation for this row accepts it under that rule, and only for a conflict row (a step from `conflict_pending` to `commit_prepared`) with no live holder, reached by a person's resolve or resume, never by a poll: `restart_synchronization_guarded` (`reservation.rs` about 3411-3416), `reacquire_synchronization_conflict_in_window` (about 2873-2879), `owned_record` (about 368-369) and the others the research listed; the builder finds every one. The owner it takes carries the row's own generation, so every check that compares the row with its evidence still holds, and the continuation's registration (a no-op when nothing changed since) and its push use the current credentials.
- A conflict pending when this ships has no record of the fences before it, so the record starts at the generation current at migration, and such a conflict can be given up but not carried (my call: the safe default).
- When the conflict is not accepted (a forgetting fence since, or the configuration cannot be read), `conflict resolve` and resume refuse with a reason that says the configuration changed and to give it up with `conflict abandon`, and `conflict show`, which stays a pure read, says the same in its next action.

The subtle path the research found (a resolve that reacquires before an unregistered URL change, whose continuation then registers it and fences its own owner, pinned by `fenced_released_resolution`) keeps its present answer; the builder checks it against the rule above.

### Naming the conflict where it holds things

- A `busy` caused by a pending conflict names it: `data.blocker` gives the conflict's operation, as vh-vsfbp gives an active holder, with `live` false (my call).
- Recovery actions gain two kinds, `conflict.show` and `conflict.abandon` (my call; additive to `RecoveryActionKind`, `src/results.rs` about 425-451), offered with that `busy`, with an updating poll's `recovery_required`, with the `ConflictPending` blocker of a promote, close or cleanup prepare, and in `conflict show`'s own next actions. Their human `next:` lines are runnable commands, as vh-vsfbp made them.
- `operation list` and `operation show` give a conflict row `failure_code` `conflict_pending` (my call), and its human line says "conflict: conflict show, then conflict resolve or conflict abandon". `next_action` keeps `resume`.

### Desktop

- The conflict sheet gains Give up, beside its existing actions, which shows the preview's paths and what stays, and confirms. A `worktree_changed` refusal names the paths; `resolution_in_progress` offers the resolve's own Resume.
- A pending conflict row (`src/desktop/model/activity/states/pending.rs` about 81-130) offers Give up beside Resume and Review changes. The desktop's general Abandon for remote rows stays off (`src/desktop/model/operations/pending.rs` about 277-293).
- The "Another share may be holding this repository" message (`src/desktop/model/operations/outcomes.rs` about 106-108) becomes one that names the conflict and opens it, when the blocker is a conflict.
- Tests check behaviour (what the model offers, what the service receives, what a refusal shows), not appearance.

### Contract text and skills

- `docs/RFC/cli-contract.md`: a `conflict abandon` row (input, preview, effects, refusals, answers); `conflict resolve` and `conflict show` gain the carrying rule; `operation list` gains `failure_code` `conflict_pending`; `busy` and the recovery actions gain the conflict's.
- `docs/RFC/git-workflow-and-conflict-recovery.md`: the conflict's lifecycle gains the give-up transition and the generation carry.
- Wave 06 Cycle 04's K-16 and the `c5_cancel` known limit are superseded; the RFC text that records the stranding says so.
- Skills, edited under `skills/` and installed again: `manyhands-sharing-and-sync` ("A conflict": giving up, show then wait, since it changes the person's worktree; and line 147's "until it is finished or cancelled" corrected) and `manyhands-recovery` (a conflict's way out; the vh-zn1fd note at about line 191 removed; the remote abandon's refusal of conflict work at about 145 stated). `conflict abandon` is a confirmed verb an agent shows and waits on, never one it runs alone.

## Constraints

- Every other conflict path keeps its present behaviour: resolve, outside repair, cancel's recoverable stop.
- The generation fence keeps fencing active rows; only a conflict row with no live holder is ever carried, and only when its target is unchanged.
- No table an older build validates changes: no new phase, column, CHECK or trigger on the existing tables. New state goes in new tables, so a desktop and a CLI of different versions sharing one data directory keep working, the older one holding only a repository whose conflict was given up, until it is upgraded (owner, 2026-12-28).
- Testing strategy (AGENTS.md): library tests first, table-driven, with an injected clock; SSH only where the transport matters.

## Tests

- **Library, the give-up** (`src/repository/remote/` tests): one table over the states table above (restore and close; already aborted; `reconciling` after an aborted resume; `applying` unrecorded; `resolution_prepared` refused; an edited path refused with its name; an unrelated change refused; a live holder refused), each checking the worktree, the index, the merge state, the step, the row, the request and that `has_pending_conflict` is false after, and that a new synchronization of another item then reserves.
- **Library, the parents:** a comment's publication (the comment saved and pending); a direct promote's child (the promotion's record stays, and submitting its request again starts its child, which meets the conflict again); a primary child after integration (local main unchanged, the parent waiting at its publication); a pull-request close's child after its closure commit (the ticket `closing`, the close waiting); and `repo sync` in the main checkout (the shared merge state gone).
- **Library, the record:** a registry made before the change gains the new tables and its validated tables are unchanged; every reader of a `conflict_pending` step skips a given-up one.
- **Library, generations:** a key change (target unchanged): resolve carries and finishes; a URL change and a remote-name change: resolve refuses with the configuration reason, and abandon succeeds; an unreadable configuration: abandon succeeds.
- **Library, naming:** a conflict-held `busy` names the conflict and offers `conflict.show` and `conflict.abandon`; `operation list` shows `failure_code` `conflict_pending`.
- **The proof:** a conflict installed without the new record (if the builder adds one) is still given up by recomputation, or refused and then given up after `git merge --abort`.
- **One SSH case** (`tests/mutation_remote/`, a `c4_conflict_abandon_` prefix): a real conflict from a synchronization, given up, then a synchronization of another item publishes and a synchronization of the same item meets the conflict again. The transport is not what is tested; this is the one end-to-end check that the pieces connect (AGENTS.md allows one per feature).
- **CLI:** `conflict abandon`'s human and JSON answers, with one golden fixture for its preview and one for its answer.
- **Desktop:** the sheet's and the pending row's Give up, and a refusal's paths, as model tests.
- **Changed answers.** Under AGENTS.md's "A changed answer", the tests that pin today's answers run by exact name and change: at least `assert_stuck_under_a_new_generation` and its callers in `tests/mutation_remote/c5_cancel.rs` (about 1475-1585), `tests/cli_remote/lifecycle.rs` about 2237-2245, the reservation tests that pin a conflict-held `busy` with no blocker (`reservation_tests.rs` about 955 and 2199-2232), and every test that names the `busy` answer or the operation list fields for a conflict (`git grep` for them).
- **Which targets run:** the `src/repository/remote/` row (its unit tests, its targets and its `mutation_remote` and `cli_remote` filters, including the conflicts row's `c4_conflict_read_`, `c4_resolution_` and `c4_conflicts_`); the `src/repository/mutation/` row; the CLI's row; the desktop's row and release lint; the skills' row; the `docs/RFC/` row.

## The two tickets

The work is split along the two tickets (my call): `01M4H33R34Z7C7EEKTY1ZCT950` delivers `conflict abandon`, the parents, the proof, the naming and the desktop; vh-zn1fd delivers the generation carry and its refusal, and depends on the first, since its refusal points at `conflict abandon`. One design covers both.

## Left to the builder

- How the proof is made (a record at install, a recomputation, or both), and the refusal codes' final names.
- The give-up table's name and columns, and whether it takes an immutability trigger like its neighbours'.
- How each parent kind continues after its child ends cancelled (the path a `request cancel` of a running child takes today), and how the preview names the parent of a direct close's primary child, which `lifecycle_parent_of` cannot map today (`state.rs` about 3962-3988): by extending the mapping, or by naming no parent there.
- How the carry is recorded, and the exact target comparison, from what the row and its window recorded.
- The desktop's wording, within its existing conventions.
