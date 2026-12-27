---
id: 01MA5ZT0P1M3854PWEG1SER5AB
title: 'Wave 08 Cycle 04: The Regression Suite Passes On Every Platform'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 04: The Regression Suite Passes On Every Platform

Ticket: vh-bj81s (`01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), branch `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md) (its sections for Cycles 04 to 06 are added in its next save). Design: [Cycle 04 design](../plans/2026-12-19-wave-08-cycle-04-platform-failures-design.md). Plan: [Cycle 04 implementation plan](../plans/2026-12-19-wave-08-cycle-04-platform-failures-implementation.md). Predecessor: Cycle 03, vh-necew (closed 2026-12-18, `95cdf242`). Successors: Cycle 05, vh-srrac (coverage, a smaller Windows and macOS test set, a time watch) and Cycle 06, vh-smwk9 (Windows and macOS speed).

Status: **approved**, 2026-12-19 (decision 18): revision 4 (Cycle document `45a771d8`, design `f3064fed`, plan `6a480ef3`), with the approval's edits in revision 5. Revision 1 had two independent reviews, revisions 2 and 3 scoped re-reviews; revision 4's edits have not been independently reviewed, and retirement's change goes through a design checkpoint with a fresh reviewer before it is written (design Part B2). Execution: subagent-driven (decision 18). Implementation: authorized, 2026-12-19. The Build change of decision 2 is done; nothing else of the Cycle has been run.

## Purpose And Authority

Cycle 02 made Build a dispatched four-platform workflow and Cycle 03 put the regression suite under nextest. Their runs showed the suite red everywhere except Linux on the owner's machine: Windows 607 of 8,525 tests, macOS 75 of 8,938, GitHub's Linux runners 3 or 4. This Cycle finds each failure's cause and fixes it, in the product when the product is wrong and in the test when the test assumes something about its host, so that Build passes on all four platforms.

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (and the Wave decisions 11 to 13 proposed for its next save: Cycles 04 to 06, the filter and partitions first, the time watch); this document's Product-Owner Decisions; AGENTS.md on main; the tickets this Cycle folds in (decision 1).

## Entry Evidence And Dependency Boundary

- Planned against main `6921dafe` (2026-12-18). The ticket's branch has main merged in.
- The Build change of decision 2 is on the branch: `f3944d5a` (a nextest filter input; Windows' regression suite in 6 jobs, macOS's in 3) and `012670a4` (the test step under PowerShell, after `f3944d5a`'s Git bash broke Windows' OpenSSL build). CI green: runs 50331208751 and 50363779801.
- The inventory (ticket checkpoints 1 to 3): Build run 50331970003 (all platforms, `f3944d5a`) and 50365398322 (Windows, `012670a4`). Windows ran all 8,525 tests, 602 failed and 5 timed out; macOS 75 failures; Linux aarch64 3 (complete run); Linux x86_64 cut off by its 165-minute timeout at test 8,016 on a runner about 1.83 times slower than Cycle 03's, with 3 failures by then.
- Two local runs of the regression profile on Linux (decision 10, the factory stopped): run A with `core.autocrlf=true`, 31 failures; run B with `TMPDIR` through a symlink, 27 failures (checkpoint 3).
- Read-only research, two path audits and two independent reviews, 2026-12-18 and 19 (checkpoints 1 to 3; design Baseline Facts), re-checked against the code where this document cites a line.
- Decision numbers: the ticket comments number decisions 3 to 11 as this document does; the ticket body's "(1)" and "(2)" are decisions 2 and 1 here.

## Scope

1. **Path identity in the product** (decisions 3 and 8): one module decides whether a path libgit2 reports names a stored or another reported place, and the product's comparisons of such paths go through it; a source scan keeps it so (K-2 to K-4).
2. **Test-side paths:** test support that hands the library a raw temporary root, and tests that match stored roots by a `/` separator (K-5).
3. **Setup, closure and retirement under `core.autocrlf=true`** (decision 11; K-6).
4. **Line endings of the repository's own files** in a Windows checkout (K-7).
5. **The Settings Manage button** off screen beside a long path (decision 4; K-8).
6. **Single causes** on macOS, Windows and GitHub's Linux runners, each fixed or, where its subject is absent on a platform, gated (decision 5; K-9 to K-12).
7. **Clippy and the desktop release lint** on Windows and macOS, and Build's toolchain condition (K-13, K-14).

Folded in (decision 1): vh-nnt39's failures, vh-8wpw1, vh-8ntfh, vh-g2tw6, vh-fq505, vh-ve2se, vh-pb7rv and vh-2cp89.

## Explicit Exclusions And Downstream Obligations

- **Speed** beyond the partitions: Cycle 06 (vh-smwk9), which also closes vh-nnt39 and sets each platform's `regression_timeout` and the nightly's from measured runs. The Windows-only timeout of the entry-limit tests (decision 9) is a timeout, not a speed-up; so is decision 14's.
- **A smaller Windows and macOS test set**, coverage and the time watch: Cycle 05 (vh-srrac).
- **The factory under `core.autocrlf=true`**: vh-w0nd1 (decision 11).
- **Other sandboxes' inherited descriptors**: vh-vcc7m (the prepare and pack sandboxes). Only the hands sandbox's launch is this Cycle's, if vh-pb7rv's cause is there (K-12).
- **Lookups by a path that no longer exists** (`read_registration` and `with_transaction`, design F-5): unchanged. Their exact-match rule is deliberate ("an unavailable alias cannot identify a registration; only its exact stored root can") and no failure depends on them (design R-3).
- **How a path is shown**: on Windows the JSON answers show the verbatim `\\?\C:\…` form. It is correct, and unchanged here; a follow-on ticket if the owner wants one (Open Questions).
- **The known load flakes** (vh-ewntb, vh-tcnyx) keep their retries; vh-s3hqv's sentinel clash is not this Cycle's.

## Departures From The Ticket And AGENTS.md

1. **Gates are approved together** (decision 5). The ticket asks for the owner's OK for each gated test; the owner chose one list in the review-ready comment, approved before the close.
2. **The factory's `core.autocrlf=true` failures leave the Cycle** (decision 11) for vh-w0nd1.
3. **The Build change and the inventory came before the plan** (decision 2).
4. **The entry-limit tests get a longer timeout on Windows** (decision 9), although speed is Cycle 06's.
5. **The ticket's first account of Windows' 145 `ExternalChange` failures was wrong** (it blamed the observation's second read) and was corrected on the ticket and in checkpoint 1 on 2026-12-18: they come from the first read's raw comparison (K-3).
6. **The whole regression profile runs for this ticket** (decision 13). AGENTS.md says nobody runs the regression suite for a ticket; here runs A and B run once at the final SHA, in place of the area's own tests at review-ready. Between steps the commands stay exact names.
7. **Build's Linux x86_64 `regression_timeout` may rise to 345 minutes** (decision 14), if a rerun of a cut-off run is cut off again; Cycle 06 resets it.

## Required Contract

K-1. **Build's filter and partitions** (decision 2, done): `build.yml` takes an optional `filter`, a nextest filterset for `suite=regression` that runs only the tests it selects, one job per platform, without the doctests and the desktop release lint; Windows' regression suite runs as 6 jobs and macOS's as 3 (`--partition count:k/n`), each with its own JUnit artifact `junit-<target>-<k>of<n>`; the test step runs under PowerShell on every platform; AGENTS.md's CI section says how to use the filter.

K-2. **One path-identity module** (decision 3), `src/repository/path_identity.rs`, `pub(crate)`, with five meanings (design Part A): the canonical form of an existing path, the error kept; whether a path libgit2 reports is at a stored canonical path, the reported side canonicalized and the stored side compared as stored, so that a link at the stored path is not followed; whether two reported paths name the same place, an error when either cannot be canonicalized (never "the same"); whether a registration Git recorded is at a stored path, its recorded spelling free of links as the product already requires elsewhere; and a path built on a canonical base (retirement's `root.join(".git")`), with a tail of plain components only, not resolved, so that absence and link checks keep their meaning. Stored paths do not change: they are canonical today.

K-3. **The product's comparisons use it** (design Part B): local sync's observation (`src/repository/local_sync/observe.rs`, the worktree checks at about lines 110 to 140) and recovery (`src/repository/local_sync/recover.rs`, about 175 to 190), where a stale registration of another worktree counts as "not this one"; context retirement, which builds every path it checks on the canonical root's `.git`, after checking one-sided that libgit2's common directory is that directory, with the outcomes of the design's Part B2 (O-1 to O-6), test-first and after a design checkpoint; the four comparisons that treat two failed canonicalizations as equal (`src/repository/cleanup.rs`, `context_retirement/instance.rs`, `promotion/observe.rs`, `remote/sync.rs`), which then refuse as each site's mismatch does today; and the hand-written canonical comparisons the scan finds, each through the module. Each converted site keeps its present policy for a registration recorded through a link (design R-16). A site found later is added, not left.

K-4. **A source scan** (decision 8; design Part C): a library test runs a scan over `src/` that fails on the patterns of a raw comparison (a libgit2 `workdir()` or `commondir()` compared with `==` or `!=`; `.canonicalize().ok()` compared; a worktree's `.path()` compared; `commondir()` joined in `context_retirement/`), outside `path_identity` and test code, except at same-source sites an allowlist names, each with its reason. The scan is a function of a directory, and the same test runs it on a temporary directory with a table of planted lines, each of which it must catch.

K-5. **Test-side paths** (design Part D): test support makes its temporary roots under the canonical temporary directory, and a test that compares a root with what the library stored compares with the canonical form; tests that look up a stored root by `LIKE '%/<name>'`, or build one with `/`, use the platform's form. Run B's path failures pass on Linux with `TMPDIR` through a symlink, and their Windows (`C:\Users\RUNNER~1\…`) and macOS (`/var/…`) counterparts pass on Build.

K-6. **Setup, closure and retirement under `core.autocrlf=true`** (decision 11): the six tests of run A outside the factory that fail by line endings pass on Linux with `core.autocrlf=true` in Git's global configuration and without it, by a fix of the product where the product compares checked-out bytes with blob bytes without Git's filters, or by a test that expects the bytes Git checks out where only the test assumed LF. No fixture pins `core.autocrlf=false` to pass. Each cause named. Because run A's fixtures write their files rather than check them out, every comparison of a file's bytes on disk with blob bytes in setup, closure and retirement is listed and made correct under the setting, and one Linux test retires, under run A's setting, a ticket whose files Git checked out; it fails before the fix.

K-7. **Line endings of the repository's files.** `.gitattributes` begins `* text=auto eol=lf`, so a checkout has LF line endings on every platform; the files already marked `-text` keep their bytes. No file's content in the index changes (every text file is LF there today). The release scripts' tests pass.

K-8. **The Manage button** (decision 4): in Settings' managed repositories, a long path shrinks and is truncated so that the row's Manage button stays visible and clickable; a Linux test with a path long enough to push the button off screen today fails before the change and passes after.

K-9. **macOS's single causes**, each fixed or gated (design Part F): the conflict and resolve-sheet tests press the save key the platform binds (`secondary-enter` is `cmd-enter` on macOS); the terminal-mode test ignores Darwin's `PENDIN` bit; `ssh_transport`'s `verify_through_agent` at its cause (by inference, a fake-agent socket path over macOS's 104-byte limit); `c4_conflict_read_display_path` left out of the case list off Linux; the APFS case-folding test (`refs/heads/manyhand\u{017f}/…`) gated off case-insensitive file systems; the `SIGXFSZ` test diagnosed, and gated off macOS only if macOS ends the child before the handler runs, named for the owner in the gate list; the remaining failures (the design's table) fixed at their causes.

K-10. **Windows' single causes**, each fixed or gated (design Part F): `factory setup` stops with `platform_unsupported` where the factory's lock is unsupported, as `factory run` does (decision 15; the CLI already answers so on Windows, so the change is the library's stop, which tests that pass a lock path reach), and its tests assert that on Windows; the CLI's key verbs, whose `KeyStore::for_current_user` fails on Windows, have their cause found by a Windows-only library test run under the CLI tests' environment and fixed, with the CLI's answers unchanged; the remaining failures (the design's table) fixed at their causes.

K-11. **The entry-limit tests on Windows** (decision 9): a regression-profile override for Windows only (`platform = 'cfg(windows)'`) gives the five tests that create 100,001 entries, and a sixth of the same kind that passed near the limit (`read_items`, 421 s), enough time to finish (the sixth is approved with these documents); they still test the real limit of 100,000.

K-12. **GitHub's Linux runners** (design Part F): vh-pb7rv's two factory tests, each reproduced locally first (a parent process holding an inheritable descriptor; the runner's resolver layout), then fixed in the hands sandbox's launch if Manyhands passes the descriptor on, or in the test if only the test does; vh-ve2se's confirm test and the three drafts tests that fail on slow runners wait for what they assert.

K-13. **Lints** (vh-g2tw6, vh-fq505): `cargo clippy --all-targets --all-features --locked -- -D warnings` and the desktop release lint pass on Windows and macOS, with code gated to the platforms that use it rather than lints allowed wholesale.

K-14. **Build's toolchain condition** (vh-2cp89): Build's and Regression's steps after the toolchain check run only when it succeeded.

K-15. **Gates listed** (decision 5): every test gated on a platform states its reason in code, and the review-ready comment lists them all, with the reason and the platforms, for the owner's approval before the close.

K-16. **The end state:** Build passes with `suite=ci` and with `suite=regression` on all four platforms (`platforms=all`), each job inside its timeout (decision 14 for Linux x86_64), apart from known flakes passing on retry. A failure that is a new flake gets a ticket and, with the owner's OK, a retry entry (AGENTS.md).

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | Done: the diff, the two CI runs, the two inventory runs (checkpoints 0 to 2) |
| K-2 | The module's table-driven unit tests: on Linux a symlinked directory, a link at a stored path, a missing path, a double failure and refused tails; on Windows (verbatim, plain and `C:/` prefixes, an 8.3 short name, case) and macOS (`/var` and `/private/var`) in filtered runs |
| K-3 | The modules' existing tests on Linux, retirement's refusal tests among them; Windows' local-sync and retirement failures pass in a filtered run; each changed site listed in a ticket comment |
| K-4 | The scan's planted-line table (each pattern caught; the same lines in test code not caught) and the clean tree |
| K-5 | Run B's 26 path failures by exact name under run B's setting, then run B whole at the final SHA; the counterparts pass in filtered Windows and macOS runs |
| K-6 | The six by exact name under run A's setting and without it; each cause in a ticket comment |
| K-7 | `git ls-files --eol`'s `i/` column before and after: unchanged; the release scripts' unit tests; the CRLF failures pass in a filtered Windows run |
| K-8 | The Linux test red before and green after; the macOS desktop failures pass in a filtered macOS run |
| K-9 to K-12 | Each failure of the design's tables passes in a filtered run, or is gated (K-15), with its cause in a ticket comment; K-12's tests fail in a local reproduction before their fix |
| K-13 | Build `suite=ci` green on Windows and macOS |
| K-14 | The diff, actionlint clean, and Build `suite=ci` green on all four (the condition does not skip a healthy run); the skip on a failed check is shown by reading only |
| K-15 | The gate list in the review-ready comment, approved by the owner |
| K-16 | Build `suite=ci` and `suite=regression`, `platforms=all`, each dispatched with the owner's approval: links and results |
| Gates | The static gates; the local CI tier; the desktop release lint; runs A and B at the final SHA (decision 13: run A fails only vh-w0nd1's 24, run B nothing); `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green |

## Product-Owner Decisions

1. **Wave 08 gains Cycles 04 to 06** (2026-12-18), in the owner's order: the failures, then coverage and a smaller test set for the slow platforms, then speed; this Cycle folds in vh-nnt39's failures, vh-8wpw1, vh-8ntfh, vh-g2tw6, vh-fq505, vh-ve2se, vh-pb7rv and vh-2cp89. Rejected: a new Wave 09; working the tickets one by one.
2. **The filter and partitions first** (2026-12-18): Build's change, and one run listing every failure, before the plan. Rejected: the filter alone; the owner's own machines.
3. **Path identity: one rule, audited** (2026-12-18): one helper decides whether two paths name the same place, and every comparison of repository, worktree and common-directory paths goes through it; Linux tests reproduce the macOS class with a symlinked temporary root, and the helper's unit tests cover Windows' forms. Rejected: fixing only the comparisons the failures show.
4. **The Manage button in the product** (2026-12-18): the path shrinks and truncates, with a Linux test that uses a long path. Rejected: shorter fixture paths or a wider test window.
5. **Gates listed at review** (2026-12-18): a test whose subject is absent on a platform (a case-sensitive file system on APFS, a Unix signal) may be gated to the platforms where it applies without asking one by one; each states its reason in code, and the review-ready comment lists them for approval before the close. A test that fails for any other reason is fixed, never gated. Rejected: asking for each.
6. **One Cycle, tasks by cause** (2026-12-18), path identity first. Rejected: splitting path identity into a Cycle of its own.
7. **`core.autocrlf=true`: measure, then decide** (2026-12-18). Rejected: pinning it off in fixtures and a follow-on; fixing everything regardless.
8. **A source scan guards path identity** (2026-12-18). Rejected: adding a nightly job with `TMPDIR` through a symlink; no guard.
9. **The entry-limit tests get a longer timeout on Windows** (2026-12-18), still testing the real limit. Rejected: a limit the tests can lower.
10. **The local measurement runs with the factory stopped** (2026-12-18).
11. **From the measurement** (2026-12-19): setup, closure and retirement are fixed to work under `core.autocrlf=true` here; the factory's 24 failures go to vh-w0nd1, filed with the owner's go-ahead. Rejected: the factory's too; pinning and a follow-on for all.
12. **The planning documents are managed documents** (standing owner preference, 2026-11-25), and the owner said to write them on 2026-12-18.
13. **Runs A and B as review-ready evidence** (2026-12-19): once, at the final SHA, in place of the area's own tests (departure 6); between steps, exact names only. Rejected: the area's own tests only.
14. **A cut-off Linux x86_64 run** (2026-12-19): rerun once with the owner's approval; if cut off again, Build's x86_64 `regression_timeout` becomes 345 (departure 7), and Cycle 06 resets it. Rejected: 345 now; leaving it to Cycle 06.
15. **`factory setup` on an unsupported lock** (2026-12-19) answers `platform_unsupported`, as `factory run` does; its tests assert it on Windows. Rejected: keeping `invalid_path` and gating the tests.
16. **Test edits** (2026-12-19): the design's named edits are approved, and so are further edits of the same kinds found during the work (canonical test roots, platform separators, platform keys, waits for what a test asserts, test-only lint gating), each recorded in the ledger. Gates still go to the owner at review (decision 5); an edit of another kind goes to the owner first. Rejected: the named list only.
17. **Module runs between steps** (2026-12-19): at the end of each of Tasks 1, 2 and 5, the changed module's existing tests run once (retirement's refusal tests among them), recorded in the ledger; everything else between steps stays exact names. Rejected: exact names only.
18. **Approved** (2026-12-19): the three documents at revision 4, with the named edits (decision 16); execution subagent-driven, implementers on Sonnet 5.5 high, the session as controller driving the dispatches, the ledger and runs A and B; implementation authorized; a follow-on ticket for Windows' verbatim paths in answers (L-2), filed the same day. Rejected: inline execution.

## Known Limits

- L-1. On macOS, whether `fs::canonicalize` gives a path's case as stored is not known here; a root typed in another case on APFS is not covered, and a `.git` the volume stores as `.GIT` makes retirement refuse (design O-4; Unverified).
- L-2. Windows' JSON answers keep showing the verbatim form of a path.
- L-3. The SSH harness keeps only a failing case's observation lines, not its panic, so an SSH case that fails on Windows or macOS is diagnosed from its observations and code.
- L-4. GitHub's runners vary in speed (one Linux run 1.83 times slower than another on the same image): the nightly's 165-minute timeout can cut off a healthy run until Cycle 06 sets timeouts from several runs.
- L-5. The local reproductions are Linux's: run A stands for Windows' `core.autocrlf=true` and run B for macOS's `/var` and Windows' short names; Windows' verbatim and `C:/` forms show only on Windows.
- L-6. A registration whose directory is gone is found only by its exact stored root (Exclusions).
- L-7. K-14's skip path is checked by reading, not by a run with a failing toolchain check.

## Open Questions

None. The execution method and the follow-on for Windows' verbatim paths were settled at approval (decision 18).

## Notes For Other Records

- **At approval:** promote the three documents to main, each with its own preview.
- **The Wave 08 save** owed after the first nightly under nextest adds Cycles 04 to 06 and Wave decisions 11 to 13 (drafted 2026-12-18); decision 13's draft (the time watch's budget) also records that GitHub's times varied 1.83 times between two runs, as vh-srrac's comment of 2026-12-18 says.
- **vh-smwk9:** a comment that the nightly's 165-minute timeout and Build's Linux x86_64 timeout (decision 14) are its to set from measured runs.
- **During the Cycle:** a ticket for each new flake, with the owner's go-ahead; each filtered dispatch with the owner's approval.
- **At the close:** the folded tickets closed, except vh-nnt39, which gets a comment that its failures are fixed and stays open for Cycle 06; AGENTS.md's "Windows' regression run does not fit that yet (vh-nnt39)" stays until Cycle 06; Cycle 04's boxes ticked in the Wave 08 document.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-18 | How to carry the platform work | decision | Wave 08 Cycles 04 to 06 (decision 1) | the owner's answer in chat |
| Planning | Windows' list covered a fifth of its tests | decision | The filter and partitions first, then one run (decision 2) | Cycle 03's run 50295750329 stopped at 1,749 of 8,525 |
| Planning | Windows' 145 `ExternalChange` failures | settled | A raw comparison in the observation's first read, not the second (departure 5) | `src/repository/local_sync/observe.rs:127-138`; `observe_tests::git_change_between_sessions_is_external_change` |
| Planning | Fix path identity by rule or by failure | decision | One rule, audited (decision 3) | two read-only audits, 2026-12-18 |
| Planning | The Manage button | decision | The product (decision 4) | `src/desktop/view/settings/repositories/manage.rs:528-548` |
| Planning | Gating a test without its subject | decision | Listed at review (decision 5) | the owner's answer in chat |
| Planning | One Cycle or two | decision | One (decision 6) | the owner's answer in chat |
| Planning | `core.autocrlf=true` | decision | Measured (decision 7), then setup, closure and retirement here, the factory to vh-w0nd1 (decision 11) | run A, checkpoint 3 |
| Planning | Keeping path identity | decision | A source scan (decision 8) | the owner's answer in chat |
| Planning | The entry-limit tests time out on Windows | decision | A Windows-only longer timeout (decision 9) | five TIMEOUTs at 600 s in run 50365398322 |
| Planning | `f3944d5a` broke Windows' OpenSSL build | settled | `012670a4`: the step under PowerShell | run 50331970003; `build.yml`'s comment on the SSH helpers |
| Review round 1, source and feasibility, at revision 1 | 2 Blocking, 6 Important, 12 Minor | settled | Blocking: comparing two canonical forms would follow a link at a stored path, so stored paths are compared one-sided (K-2, design R-13); Task 1's commit would fail clippy on unused functions, so each function lands with its first user (plan Tasks 1 and 2). Important: the common directory canonicalized once per operation (R-1); a stale registration is "not this one" (R-14); named edits added (the `mklink` test, run B's three, `admin()`'s test callers); the scan narrowed and made testable on planted files (Part C); the deleted-directory fallbacks left as they are (R-3, Exclusions); the key store diagnosed by a library test, the CLI's answers unchanged (R-8). Minor: `platform` exists in nextest 0.9.143 (U-1 resolved); `under`'s tail plain components only; the `i/` column compared; reproductions before K-12's fixes; the first filtered run after Tasks 3 and 4; the counts; the Manage button's styles from `row.rs` | the reviewer's report; `src/repository/local_sync/recover.rs:150-190`; `src/repository/context_retirement/execution.rs:112-114` |
| Review round 1, contract and consistency, at revision 1 | 2 Blocking, 11 Important, 7 Minor | settled, except decisions 13 to 16 | Blocking: whole-suite runs needed a decision (decision 13, departure 6); the review-ready evidence made one rule at the final SHA (Gates row, plan Task 12). Important: run B's three and the `mklink` test named; factory setup's answer (decision 15); R-8 without a contract change; no fixture pinning (K-6); Linux x86_64's timeout (decision 14); filters listed by table row; a stop rule after the first filtered run (design R-9); vh-nnt39 stays open (Notes); vh-vcc7m left separate (Exclusions); release checkouts in Risks. Minor: the scan defined, decisions 3, 5 and 11 restated as recorded, the gate shapes (R-6), obligations carried (Notes), plan details | the reviewer's report; checkpoints 2 and 3; `src/bin/manyhands-cli/dispatcher.rs:825`; `src/factory/setup.rs:463-474` |
| Review round 1, owner questions | Whole-suite evidence, Linux x86_64's timeout, factory setup's answer, test edits | decision | Decisions 13 to 16 | the owner's answers in chat |
| Review round 2, scoped re-review with an adversarial brief, at revision 2 | 0 Blocking, 9 Important, 6 Minor | settled, except decision 17 | Important: canonicalizing the common directory once would follow a `.git` swapped after the plain-path check, and the path builders have no single operation to receive it, so retirement builds on `root.join(".git")` after a one-sided check, stated as outcomes O-1 to O-6, test-first with a design checkpoint (design Part B2, R-1; the planning skill's rule for a mechanism that review keeps faulting); `remote/sync.rs:685` and `instance.rs:325-328` one-sided; hand-written canonical comparisons routed through the module, the allowlist same-source only (decision 3); `Worktree::path()` is recorded text, so the policy for a registration through a link is stated (R-16); the filters written by test path and each clause checked to select tests; K-6 widened to every disk-against-blob comparison in setup, closure and retirement, with a checkout-then-retire test (decision 11); R-8's test under the CLI tests' environment; module runs between steps (decision 17). Minor: the scan's exclusions, literals and operands; the sixth entry-limit test; `factory setup`'s CLI answer on Windows unchanged; filters joined with `|`; `Worktree::path()`'s Windows spelling (U-8) | the reviewer's report; `src/repository/context_retirement/execution.rs:112-114`, `instance.rs:207-210`, `run.rs:995-1003`; `src/bin/manyhands-cli/dispatcher.rs:65-67` |
| Review round 2, owner question | Module runs between steps | decision | Decision 17 | the owner's answer in chat |
| Review round 3, scoped re-review, at revision 3 | 0 Blocking, 2 Important, 8 Minor | settled | Important: retirement's rule restated as the paths under the common directory that the absence checks strip (`git.path()`'s `HEAD.lock` included, `identity()` added), with the paths outside it (the worktree, the item file, `require_registration_identity`'s recorded links) kept as they are (design Part B2); R-16 keeps each site's present policy for a registration recorded through a link, as `branch_checked_out_in_another_worktree` already does (`registered_at`), rather than changing it. Minor: the O-3 hook named; `.GIT` and trailing-dot aliases (O-4, U-9); `instance.rs:323-329` as `same` until Task 2; R-8's next step if the library test passes; pattern 2's function and `?` forms, `discovery.rs` 1123-1140 converted; decision 3 cited for the same-source allowlist; platform-gated filter clauses checked by reading; wording | the reviewer's report; `src/repository.rs:12452-12485`; `src/repository/context_retirement/run.rs:945` |
