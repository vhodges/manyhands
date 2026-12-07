# Wave 07 Cycle 05 Execution Ledger

Ticket vh-j4qek (`01M91AM5Y32PZEESZFJ7P4NAG4`), worktree `.manyhands/worktrees/01M91AM5Y32PZEESZFJ7P4NAG4`, branch `manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`. Plan: managed document `01M967SNG0AHFBB202NQJX61R6` at `0963099b`; design `01M967SMAK6TGK2GFHE5EBN1R8` at `e2bb1332`; Cycle document `01M967SK60272SECG4R0XMZ0Y1` at `6c421d68`. Each is on its own document branch until it is promoted after closure.

## Baseline

- Approval: the owner approved the three documents at revision 4 on 2026-12-06 (Cycle document decision 8), with unplanned test edits approved in advance and subagent-driven execution (implementer `cycle-implementer`, Sonnet 5.5 at high effort; the most capable model for the design checkpoints of Tasks 3 and 7, the security review of Task 9 and the final review). The owner authorized implementation after the prerequisite fix vh-nm6hs (decision 9), which merged at `fc563743`. Revisions 4 to 6 have not been independently reviewed. Recorded on the ticket in comment `01M976472WMXJ11QZ4X2K8X0MG`.
- Merge: `origin/main` `fc563743` was already in the branch: the `item sync` that published the planning comment merged it at `e60a6479`. `git merge origin/main` was a no-op ("Already up to date"); `git merge-base --is-ancestor origin/main HEAD`: yes. HEAD `71bb0eea` (the approval comment), equal to `origin/manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`. Worktree clean.
- Since planning (`b56e4bc6`), main gained only vh-nm6hs (`fc563743`): `src/repository.rs`, `src/repository/remote/sync.rs`, `src/repository/comment_publication.rs`, `src/repository/bridges/folder.rs` and tests. None is a file this plan changes.
- Baseline build: `devenv shell -- cargo check --all-features --locked` passed, 57.87 s (63 s with Devenv's start).
- Peer: the session `manyhands-99` (Cycle 04, closed) holds no cargo and is told before each cargo command.
- SDD workspace (git-ignored): `.superpowers/sdd/2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation/`, holding briefs, reports and review packages. This ledger is the durable record.

## Corrections

Task 0 Step 3 re-checked F-1 to F-26 at `71bb0eea` (a read-only agent, its report in the SDD workspace as `task-0-references.md`; C-3 checked again by the orchestrator in `merge.c`). 22 hold, 3 moved, 1 changed. Nothing in `src/factory/`, `src/canonical*`, `src/desktop/`, `Cargo.toml`, `Cargo.lock`, `docs/RFC/` or `docs/PRD/` differs from `b56e4bc6`. The `src/factory/mod.rs` layout matches F-3; no new module name collides; the `factory::<module>_tests::<test>` paths match how existing tests attach (`lib.rs:5`, `pub mod factory;`); `desktop::model::edit::fields::tests` holds both tests F-6 names (`fields_tests.rs:141`, `:217`); the RFC's example blocks of F-16 are at `docs/RFC/implementation-queues.md:119` and `:137`, read by `workflow_tests.rs:23` and `agent_tests.rs:687`, `:696`; the PRD is at 0.3.

- C-1 (F-4, moved): the path arms of `classify_canonical_path` are `src/canonical.rs:905-907` (ticket) and `:908-919` (comment), not `:906-908`.
- C-2 (F-11, moved): `commit_quick_parse` is `commit_list.c:125-168`; grafts are applied at `commit.c:561-566`.
- C-3 (F-12, changed): only "no merge base" is `NotFound` (`merge.c:117-121`, `:249-253`). A commit the walk cannot read fails `merge_bases` with `-1` (`merge.c:245-247`, `:259-261`), which `git2` reports as `GenericError`, not `NotFound`. Design Part A's sentence "A commit deeper in the history that cannot be read also gives `NoMergeBase`" and R-2's "reports a missing commit as no base" are wrong on that point. Ruling X-1 below.
- C-4 (F-15, moved): the ticket create's branch from the primary's HEAD is `src/repository.rs:2781-2790`, not `:2746-2753` (already so at `b56e4bc6`).
- C-5 (unverified): the design's `special_fold` cites Git's `path.c:174-192`; Git's own source is not on this machine. libgit2's counterpart is `validate_dotgit_ntfs_generic`, `libgit2/src/libgit2/path.c:155-196`. Task 3's rows pin the behaviour.
- C-6 (note): `Index::add` refuses non-standard modes ("invalid entry mode"), so F-8's "`tree_commit` writes any mode" holds for the standard modes only; raw modes such as `170000` and `160755` go through `Odb::write`, as the plan's Fixtures rule already says (read in the C source, not run).

None of these changes a decision. C-3 changes the reason one edge case reports, under X-1.

## Pre-flight scan

Before Task 1, a read-only reviewer on the most capable model scanned the plan against the design and the Cycle document (report `preflight-scan.md` in the SDD workspace): 1 Blocking, 5 Important, 10 Minor. Every task's guard and approval step numbers match design Parts B and C, and every rule and reason a row asserts is defined in the design under the same name. Its tables follow, then the orchestrator's rulings, P-1 to P-16, each resolving the finding of that number. None changes a decision, a contract or acceptance; P-3 follows K-10 and K-17 as written. The rulings go to every implementer as `preflight-rulings.md`.

Inputs: plan `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md` (document worktree `01M967SNG0AHFBB202NQJX61R6`), design (worktree `01M967SMAK6TGK2GFHE5EBN1R8`), Cycle document (worktree `01M967SK60272SECG4R0XMZ0Y1`), code at the ticket worktree HEAD `71bb0eea`. Citations: `P:n` plan line, `D:n` design line, `C:n` Cycle document line.

Checked and agreeing, so not repeated below: the guard's step numbers per task (Task 2 steps 1 to 4, Task 3 step 5, Task 4 steps 6 and 7, Task 5 steps 8 and 9, Task 6 steps 10 to 12) match design Part B's order (D:146-157), and Task 7's "steps 1 to 6 of its order" plus Task 8's step 4 match Part C (D:186-193). Every rule and reason any test row asserts is defined in design Part B's table (D:133-142) or in `ApprovalReason` (D:182) under the same name and rule or step. Every crate-private item a task lists is used by that task's production code, except the risks in P-5 and P-12.

### Pair Table

| # | Tasks | Shared file or interface | Earlier task produces | Later task consumes or assumes | Agree? |
| --- | --- | --- | --- | --- | --- |
| 1 | 0 → 9 | RFC-reading tests | Step 3 lists "the RFC example blocks of F-16 and the tests that read them" (P:99) | Step 2 runs them "(Task 0 lists them)" (P:234) | Yes |
| 2 | 1 → 2, 3 | `identity.rs` → `guard.rs` | `FactoryIdentity { name, email }`, `worker()`, `text()` (P:109) | `GuardInput.worker: &FactoryIdentity` (D:118); rule 1 compares the author's and committer's name and email with it (D:150) | Yes |
| 3 | 1 → 5, 6 | `text()` | as above | a comment's `created_by` must equal the worker's `text()` (D:153) | Yes |
| 4 | 1 → 7 | `is_factory_address`, `dispatcher()` | P:109 | a person's change uses `!is_factory_address(author email)`; R-31's exception is "authored as `Manyhands Factory <noreply@manyhands.invalid>`" (D:187, D:191) | Yes |
| 5 | 1 to 8 | `mod.rs` | each task's `mod`, `#[cfg(test)] mod` and re-export lines (P:91) | additive | Yes |
| 6 | 2 → 3 | `history.rs`, `history_tests.rs`, `history_fixture.rs`, `guard.rs`, `guard_tests.rs` | `Bounds` (commit size, new commits, new tickets) and `DEFAULT`; `reachable(…, limit)`; step 3 mapping the limit to `too_many_commits` (D:148) | Task 3 adds `Bounds` fields; Task 3's `rule_1_new_commits` rows "new commits one past a small new-commits bound (`too_many_commits`), and at it" (P:143) exercise Task 2's step 3 | Partly. `reachable` answers `TooLarge` both for the limit and for an oversize commit, and no Task 2 guard row covers the `too_many_commits` mapping, so a wrong mapping first shows in Task 3. A Task 2 test that builds `Bounds { … }` without `..Bounds::DEFAULT` stops compiling in Task 3. Passing rows: P-2. Red runs: P-7 |
| 7 | 2 → 4 | `history.rs`, `guard.rs`, `guard_tests.rs` | `Reader`, `is_ancestor`, the steps 1 to 4 pipeline | `merge_base` reads both commits through `Reader` (D:94); passing rows rerun under rules 3 and 6 (P:164) | Interface yes; rows P-2 |
| 8 | 2 → 5 | `guard.rs` | `GuardPass` with `began` and `status` empty (P:122) | Task 5 fills them (P:172); rule 4 requires S's `ticket.md` to be conforming and mode `100644` (D:153, C:126) | Interface yes; a Task 2 or 3 passing row that compares a whole `GuardPass`, or whose S has no conforming `ticket.md`, fails in Task 5 (P-2) |
| 9 | 2 → 6 | `guard.rs`, `guard_tests.rs` | new-ticket detection, `new_tickets`, `refs` (D:147) | rule 7: the ID unknown, including "the name of a local … `manyhands/ticket/` … branch"; the ID's time within the run; branched from P; a conforming `ticket.md` (D:155) | No for rows built naively: Task 2's passing new-ticket rows (P:126) are refused in Task 6 if the fixture `set_ref`s the new branch into the clone or picks an ID outside a run window that Task 2 never defines (P-2) |
| 10 | 2 → 7 | `history.rs` | `check_repository`, `reachable` without a limit, `is_ancestor`, `Reader` | approval order items 1 to 3 (D:186-188) | Yes |
| 11 | 2 → 8 | `history_fixture.rs` | `World::new` (`Repository::init` in a `TempDir`, so it has a working tree), `plant` | `the_merge_ignores_gitattributes` plants `info/attributes` and writes the working tree's `.gitattributes` (P:223) | Yes, if `World` exposes its work directory; Task 8's Files omit the fixture (P-11) |
| 12 | 3 → 4 | `paths.rs`, `history.rs`, `history_tests.rs`, `raw_tree` | `fold`, `special_fold`, `Reader::tree`, counters, depth and path-length bounds | `check_tree_names` folds with them; `snapshot` shares or keeps apart counts as Task 3's checkpoint decides; `tree_names` builds with `raw_tree` (P:159) | Yes |
| 13 | 3 → 4, 5 | `history_tests::the_default_bounds_are_k3` | pins `Bounds::DEFAULT` to K-3 (P:142), which can hold only the fields that exist after Task 3 | Task 4 adds snapshot paths and bytes, Task 5 file sizes, parsed bytes and new comments; neither task says to extend the pin | No (P-4) |
| 14 | 3 → 5, 7 | `history.rs` | `Reader::tree`: validates every entry, `read_header` of each, and counts toward the distinct-tree, entry and byte totals (D:92) | `lookup` checks only "the entry it takes" and "counts toward no other bound" (D:93); K-3 lookups count toward none (C:112); the approval's status reads count toward none (R-9) | Risk: `lookup` cannot reuse `Reader::tree` as Task 3 builds it, and Task 3's checkpoint does not address lookups (P-12) |
| 15 | 3 → 5 | `paths.rs` | `special_fold` | `is_special` (D:104) | Yes. The File Map gives `paths.rs` to Tasks 3 and 4 only (P:87); Task 5 modifies it (P-11) |
| 16 | 3 → 6 | `Reader::tree` | the tree validation | attack rows for `malformed_tree` and `git_directory` (P:191) | Yes |
| 17 | 4 → 5 | `guard.rs` | `agent_changes(reader, s, t, b, m) -> Result<Vec<Vec<u8>>, HistoryProblem>`: paths only (P:155) | rule 4 needs S's versions (comments "absent from S", "a path of the folder present in S"); rule 5 needs the `id` "E has at the same path or at a path T no longer has" (D:153-154) | No (P-5) |
| 18 | 4 → 6 | `paths.rs`, `history.rs` | `check_tree_names`, `merge_base` | rule 7's names and base (D:155) | Yes |
| 19 | 4 → 8 | `history.rs` | `Snapshot`, `Version`, `snapshot`, `merge_base`; E per K-6 | `merge_snapshots` (D:197-202); step 4 | Yes; E's rule and `merge_snapshots`' first rule are the same logic (P-13) |
| 20 | 5 → 6 | `guard.rs`, `history.rs`, `history_fixture.rs` | rule 4's ticket and comment checks, `lookup`, `ticket_front_matter`, `is_special`, `comment_text` | rule 7's "comments as in rule 4"; K-14's per-commit ticket checks (D:155-156) | Yes; reuse is not stated (P-13) |
| 21 | 5 → 7 | `history.rs` | `ticket_front_matter(reader, commit, &ItemId)`, keyed by commit; `status_of(&Mapping)` | the approval "memoises a status by the file's blob ID" (D:95) | Partly: Task 7 needs a blob-keyed read, and its Files do not include `history.rs` (P-11) |
| 22 | 5 → 8 | `ticket_front_matter` | `Err(TicketUnreadable)` "when it is not a regular blob" (D:95), with "regular" being mode `100644` (R-4, D:240) | step 4 row "a change of `ticket.md`'s mode" voids with `content_changed` (P:222; K-19, C:144) | No (P-3) |
| 23 | 5 → 8 | `Reader::blob(oid, limit)` | file-size and parsed-bytes reads | step 4's 16 MiB merge limit (R-24) and its comments of at most 256 KiB | Yes |
| 24 | 7 → 8 | `approval.rs`, `approval_tests.rs` | `approval_check` through RFC step 3; the base history; the holding rows | Task 8 adds step 4, reruns every approval test (P:226) and builds "on Task 7's base history" (P:222) | Partly: Task 7's holding rows must also hold under step 4 (P-2); the "not `revoked`" row (P-8) |

### Per-Task Table

| Task | Files against steps | Red runs against "Red first" (P:42) | Rows answerable by the task's own code | Other |
| --- | --- | --- | --- | --- |
| 0 | Agree | n/a | n/a | The untracked ledger shows Task 0 in progress |
| 1 | Agree | Step 2 runs one stub returning `false`: the `false` rows and the `text()` rows cannot be red (P-9) | Yes | Desktop tests run on their own under `--bin manyhands`, as the Global Constraints say |
| 2 | Agree | Three tables, two stubs: agree | Yes: every refusal row's reason comes from steps 1 to 4 | Passing rows must be built for the whole guard (P-2); "after reading at most 11" and "before it is read" are not observable as written (P-10); `Display`, `number()` and `as_str()` are untested (P-14) |
| 3 | Agree. Step 6 says "four tables" for five tests (`folds_and_special_folds`, `trees_and_their_validation`, `the_bounds`, `the_default_bounds_are_k3`, `rule_1_new_commits`), and the pin's red stub is not defined | Rows answered by Task 2's step 3 (P-7) | Yes. `the_bounds`' depth, path-length and ten-commit rows need a tree walk in `history.rs` that the Interfaces do not name; the checkpoint decides it | The checkpoint omits the design's list of hostile inputs (P-6); Step 7 writes to the ledger (P-15) |
| 4 | Agree | Five tables: agree | Yes | `agent_changes`' signature (P-5); ambiguous rows in `tree_names` and `rule_3_and_rule_6` (P-16); the pin is not extended (P-4) |
| 5 | Step 1 writes `history_tests::lookups_and_front_matter`, but Files omit `history_tests.rs` | Three tables: agree | Yes: every refusal comes from steps 8 and 9 | The reading of "regular" is not pinned (P-3); `status_of` and `lookup` risks (P-12); the pin (P-4) |
| 6 | Files omit `history_fixture.rs`, though the File Map gives it "2 onward"; Task 6 may need an ID-at-a-time helper | Four tables: agree | Yes: the attack rows answered by earlier steps are present by Task 6 | Reuse of rule 4's checks (P-13) |
| 7 | Files omit `history.rs` (for the blob-keyed status read) and `history_fixture.rs` | The "not `revoked`" row is green against both stubs (P-8) | Yes, except that the body-change row's answer changes in Task 8, as the plan itself notes | Holding rows must survive step 4 (P-2); the checkpoint writes to the ledger (P-15) |
| 8 | Agree, apart from the fixture (P-11) | Step 1's "each row run alone by exact name" cannot be done (P-1) | The mode row cannot be met under the natural Task 5 reading (P-3) | "holds after changes to `status`" must be built from factory commits, because a person's status change after A is `revoked` at step 2 (P-2) |
| 9 | Agree; run by the orchestrator | n/a | n/a | n/a |
| 10 | Agree | n/a | n/a | n/a |

### Rulings on the findings

These bind every task. They resolve conflicts the pre-flight scan found in the plan; the design stays the spec. Where a ruling names a task, it applies to that task's brief.

- P-1 (Task 8 Step 1): `factory::merge_tests::the_file_merge` runs alone with `-- --exact` in its first red run and its first green run, so its first row's `file_merge` is the first libgit2 call in that test process (F-25). Its rows make no other `git2` call before the first `file_merge`.
- P-2 (Tasks 2, 3, 5, 7, 8; the clean-run rule): every passing guard row is a run the whole of design Part B passes, not only the steps of its own task, so later tasks rerun it unchanged: S on the published ticket branch (`refs/remotes/origin/manyhands/ticket/<ID>`) with a conforming mode-`100644` `ticket.md` at status `implementing`; the worker `implementer-1`; the run from second 1000 to 2000, every new commit's committer time and every new ID's ULID time inside it; new ticket branches only in the returned list, never as refs in the clone, each cut from a published primary commit with a conforming `ticket.md` at status `open`; parents from P or the run, not from the ticket's published branch beyond S; `Bounds` built as `Bounds { <field>: n, ..Bounds::DEFAULT }`; assertions only on the fields the row is about. Every holding approval row holds under step 4 too: after A only the status (changed by factory commits), the five field keys (`queue`, `priority`, `assignee`, `worker`, `worker_since`) and comments change, and the input's primary is the primary the history last merged. Put the shared construction in `history_fixture` helpers. A later task that must still adjust an earlier row of this Cycle says so in its report (the orchestrator logs it as a ruling; E-n is only for pre-existing tests).
- P-3 (Tasks 5, 8): in `ticket_front_matter`, "a regular blob" is a blob entry of mode `100644` or `100755`; a symbolic link, a submodule or a tree is `TicketUnreadable` (K-17 gives a status with no mode condition). Rule 4 checks S's `ticket.md` mode explicitly: any mode but `100644` refuses as `ticket_unreadable`, subject its path (K-10; the only reason step 8 has for S). T keeps `ticket_not_regular` as designed. Task 5 adds a `100755` row to `lookups_and_front_matter` (reads the front matter) and an S-at-`100755` row to `rule_4_manyhands` (`ticket_unreadable`).
- P-4 (Tasks 4, 5): `history_tests::the_default_bounds_are_k3` pins every `Bounds::DEFAULT` field that exists when it runs; Task 4 and Task 5 each extend it with the fields they add, so that after Task 5 it pins all of K-3's values. Task 5's Files include `history_tests.rs`.
- P-5 (Tasks 4, 5): `agent_changes` takes the four snapshots instead of a reader: `agent_changes(s: &Snapshot, t: &Snapshot, b: &Snapshot, m: &Snapshot)`, returning the agent's changed paths (a `Result` only if something in it can still fail). E (K-6) comes from one crate-private helper that `agent_changes` and Task 5's rule 5 both use. Guard step 6 takes each snapshot once and keeps them for steps 8 and 9, so K-3's snapshot totals count each once. Task 4's `the_agents_changes` rows build their snapshots with `snapshot`.
- P-6 (Task 3): Step 4 adds the row "a deep chain of long names ending in a wide reused tree refuses within the path-length or entries-in-all bound (`TooLarge`)". The Step 7 checkpoint maps each hostile input of the design's Design Checkpoint Obligations to the row that covers it (Task 2's oversize commit; Task 3's oversize tree, the 129-level chain, the long-name chain and the ten wide commits; Task 4's 21-level tree; Task 5's comment bound and 257 KiB `ticket.md`) and says how `lookup` validates the entry it takes without counting (P-12).
- P-7 (red runs, guard and approval tables): the two stubs replace the whole of `guard_with` or `approval_check_with` (or the function the table calls): a fixed pass, and one fixed refusal whose rule and reason no row of the table expects (except P-8).
- P-8 (Task 7): for `steps_1_2_5_and_3`, the refuse-all stub answers step 2, `revoked`, so the row "a person's commit after A that changes only the body is not `revoked`" is red against it.
- P-9 (pure tables): each runs red against two different fixed stubs, so every row is red in one: `false` and `true` for `is_factory_address`; the identity and the empty string for `fold` and `special_fold`; `Ok(None)` and `Ok(Some(empty))` for `file_merge` (or the equivalent two fixed answers of its signature).
- P-10 (Task 2): the commit-chain row is a chain of 12 whose oldest commit is removed (on the reopened handle): with a limit of 10 it gives `TooLarge`, not `MissingObject`; a chain of 10 passes. The oversize-commit row's object content is not a parseable commit, so `TooLarge` (not a parse error) shows the size was checked from the header before the object was read.
- P-11 (Files): Task 5 also modifies `history_tests.rs` and `paths_tests.rs` if `is_special` gets rows; Task 7 may modify `history.rs` (the approval's blob-keyed status read); Tasks 6, 7 and 8 may modify `history_fixture.rs`; Task 5 modifies `paths.rs` (`is_special`); Task 3 Step 6 runs five tables.
- P-12 (Task 5): `GuardPass.began` and `status` are read with `status_of`, so it has a production caller in Task 5. `lookup` validates only the entry it takes and counts toward no bound (design Part A), as Task 3's checkpoint decides.
- P-13 (Tasks 6, 8): no duplicated logic. Task 6's rule 7 and the every-new-commit check reuse rule 4's helpers (ticket file, protected keys, status, comments). Task 8's `merge_snapshots` reuses Task 4's per-path decision behind E and adds the file merge.
- P-14 (Tasks 2, 7): Task 2's `rule_2_refs` NUL-name row also asserts the refusal's `to_string()`, with the NUL escaped; Task 7 asserts one `ApprovalVoid` `to_string()`.
- P-15 (all tasks): implementers commit; they do not push, edit the ledger, or add ticket comments. "Record" and "write down, in the ledger" mean the task's report file, which the orchestrator copies into the ledger. A design-checkpoint step (Task 3 Step 7, Task 7 Step 3) ends that dispatch: write the checkpoint into the report and stop; the orchestrator reviews it and resumes the implementer.
- P-16 (Task 4): the `ß`/`ss` row of `tree_names` is `FoldsAlike`. A rule 6 subject is the folder's path joined with the offending name: for `FoldsAlike`, the second of the two names in byte order; for `ManyhandsAlias`, `ShortName` and `NotUtf8`, that one name.
- X-1 (Task 4, from Task 0's correction C-3): `merge_base` maps a `merge_bases` error with code `NotFound` to `NoMergeBase(a, b)` and any other error to `Unreadable(<message>)`, after reading both commits first.

## Tasks

- Task 0: complete. Precondition confirmed (decisions 8 and 9); main merged (no-op, `e60a6479`); references re-checked (C-1 to C-6, ruling X-1); pre-flight scan ruled (P-1 to P-16); baseline `cargo check` 57.87 s; this ledger committed.
- Task 1: complete (commits `f3be3393..cf7012e1`, review clean). `feat(factory): the factory's identities`: `src/factory/identity.rs` (constants, `FactoryIdentity`, `is_factory_address`), re-exports in `mod.rs`; the desktop's `is_person` calls `is_factory_address` and `NOT_A_PERSON` is gone (R-11). Tests run by exact name: `factory::identity_tests::factory_addresses_are_never_people` (green); `desktop::model::edit::fields::tests::queue_and_assignee_suggestions_follow_their_rules` and `identities_are_suggested_from_every_ticket` (green, unchanged). Static gates clean. Task review (Sonnet): spec compliant, approved; 0 Critical, 0 Important, 3 Minor (deferred, below). The implementer's first cold build took about 30 minutes.

## Rulings

- X-1 (C-3): `merge_base` maps a `merge_bases` error with code `NotFound` to `NoMergeBase(a, b)`, and any other error to `Unreadable(<message>)`, after reading both commits first (R-2 otherwise unchanged). Why: libgit2 answers `NotFound` only for no base; a commit it cannot read deeper in history is a generic error, and calling that "no merge base" would misname it. Both refuse, so K-4 and decision 4 are unaffected. Cost if wrong: one error mapping in Task 4; carried to Task 4's dispatch.

## Red runs

- Task 1, `factory::identity_tests::factory_addresses_are_never_people` (P-9): stub `is_factory_address` = `false` with `text()` = `"stub"`: FAILED (the true rows and both `text()` rows); stub = `true`: FAILED (the false rows and both `text()` rows). Every row red in one run. Green after the implementation.

## Gate runs

None yet.

## Review and closure

Deferred to the final review's fix wave:

- D-1 (Task 1, Minor): `identity_tests` has no row with several `@` (for example `a@manyhands.invalid@example.com` false, `a@b@manyhands.invalid` true), so "the text after the last `@`" (K-16) is not pinned; the desktop cannot reach it, but Task 7 calls `is_factory_address` on raw commit authors. Also no row for the empty string or `@manyhands.invalid` (empty local part, currently true). The `FACTORY_EMAIL` row duplicates the literal row (harmless).
