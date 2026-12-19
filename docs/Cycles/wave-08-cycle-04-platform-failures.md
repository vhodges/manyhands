---
id: 01MA5ZT0P1M3854PWEG1SER5AB
title: 'Wave 08 Cycle 04: The Regression Suite Passes On Every Platform'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 04: The Regression Suite Passes On Every Platform

Ticket: vh-bj81s (`01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), branch `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md) (its sections for Cycles 04 to 06 are added in its next save). Design: [Cycle 04 design](../plans/2026-12-19-wave-08-cycle-04-platform-failures-design.md). Plan: [Cycle 04 implementation plan](../plans/2026-12-19-wave-08-cycle-04-platform-failures-implementation.md). Predecessor: Cycle 03, vh-necew (closed 2026-12-18, `95cdf242`). Successors: Cycle 05, vh-srrac (coverage, a smaller Windows and macOS test set, a time watch) and Cycle 06, vh-smwk9 (Windows and macOS speed).

Status: **draft**, revision 1, 2026-12-19. Not yet independently reviewed. Nothing in it is approved. Implementation is not authorized, except the Build change of decision 2, which is done.

## Purpose And Authority

Cycle 02 made Build a dispatched four-platform workflow and Cycle 03 put the regression suite under nextest. Their runs showed the suite red everywhere except Linux on the owner's machine: Windows 607 of 8,525 tests, macOS 75 of 8,938, GitHub's Linux runners 3 or 4. This Cycle finds each failure's cause and fixes it, in the product when the product is wrong and in the test when the test assumes something about its host, so that Build passes on all four platforms.

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (and the Wave decisions 11 to 13 proposed for its next save: Cycles 04 to 06, the filter and partitions first, the time watch); this document's Product-Owner Decisions; AGENTS.md on main; the tickets this Cycle folds in (decision 1).

## Entry Evidence And Dependency Boundary

- Planned against main `6921dafe` (2026-12-18). The ticket's branch has main merged in.
- The Build change of decision 2 is on the branch: `f3944d5a` (a nextest filter input; Windows' regression suite in 6 jobs, macOS's in 3) and `012670a4` (the test step under PowerShell, after `f3944d5a`'s Git bash broke Windows' OpenSSL build). CI green: runs 50331208751 and 50363779801.
- The inventory (ticket checkpoints 1 to 3): Build run 50331970003 (all platforms, `f3944d5a`) and 50365398322 (Windows, `012670a4`). Windows ran all 8,525 tests, 602 failed and 5 timed out; macOS 75 failures; Linux aarch64 3 (complete run); Linux x86_64 cut off by its 165-minute timeout at test 8,016 on a runner about 1.83 times slower than Cycle 03's, with 3 failures by then.
- Two local runs of the regression profile on Linux (decision 10, the factory stopped): run A with `core.autocrlf=true`, 31 failures; run B with `TMPDIR` through a symlink, 27 failures (checkpoint 3).
- Read-only research and two path audits, 2026-12-18 (checkpoints 1 to 3; design Baseline Facts), re-checked against the code where this document cites a line.

## Scope

1. **Path identity in the product** (decisions 3 and 8): one module decides whether paths name the same place, and every comparison of a path libgit2 reports with a stored or canonical path goes through it; a source scan keeps it so (K-2 to K-4).
2. **Test-side paths:** test support that hands the library a raw temporary root, and tests that match stored roots by a `/` separator (K-5).
3. **Setup, closure and retirement under `core.autocrlf=true`** (decision 11; K-6).
4. **Line endings of the repository's own files** in a Windows checkout (K-7).
5. **The Settings Manage button** off screen beside a long path (decision 4; K-8).
6. **Single causes** on macOS, Windows and GitHub's Linux runners, each fixed or, where its subject is absent on a platform, gated (decision 5; K-9 to K-12).
7. **Clippy and the desktop release lint** on Windows and macOS, and Build's toolchain condition (K-13, K-14).

Folded in (decision 1): vh-nnt39's failures, vh-8wpw1, vh-8ntfh, vh-g2tw6, vh-fq505, vh-ve2se, vh-pb7rv and vh-2cp89.

## Explicit Exclusions And Downstream Obligations

- **Speed** beyond the partitions: Cycle 06 (vh-smwk9), which also closes vh-nnt39 and sets each platform's `regression_timeout` and the nightly's from measured runs. The Windows-only timeout of the entry-limit tests (decision 9) is a timeout, not a speed-up.
- **A smaller Windows and macOS test set**, coverage and the time watch: Cycle 05 (vh-srrac).
- **The factory under `core.autocrlf=true`**: vh-w0nd1 (decision 11).
- **How a path is shown**: on Windows the JSON answers show the verbatim `\\?\C:\…` form. It is correct, and unchanged here; a follow-on ticket if the owner wants one (Open Questions).
- **The known load flakes** (vh-ewntb, vh-tcnyx) keep their retries; vh-s3hqv's sentinel clash is not this Cycle's.

## Departures From The Ticket

1. **Gates are approved together** (decision 5). The ticket asks for the owner's OK for each gated test; the owner chose one list in the review-ready comment, approved before the close.
2. **The factory's `core.autocrlf=true` failures leave the Cycle** (decision 11) for vh-w0nd1.
3. **The Build change and the inventory came before the plan** (decision 2).
4. **The entry-limit tests get a longer timeout on Windows** (decision 9), although speed is Cycle 06's.
5. **The ticket's first account of Windows' 145 `ExternalChange` failures was wrong** (it blamed the observation's second read) and was corrected on the ticket and in checkpoint 1 on 2026-12-18: they come from the first read's raw comparison (K-3).

## Required Contract

K-1. **Build's filter and partitions** (decision 2, done): `build.yml` takes an optional `filter`, a nextest filterset for `suite=regression` that runs only the tests it selects, one job per platform, without the doctests and the desktop release lint; Windows' regression suite runs as 6 jobs and macOS's as 3 (`--partition count:k/n`), each with its own JUnit artifact `junit-<target>-<k>of<n>`; the test step runs under PowerShell on every platform; AGENTS.md's CI section says how to use the filter.

K-2. **One path-identity module** (decision 3), `src/repository/path_identity.rs`, `pub(crate)`. For a path that exists, its canonical form, the error kept. Two existing paths are the same place when their canonical forms are equal; if either cannot be canonicalized the answer is an error, never "the same". A path built on a directory libgit2 reports (its common directory, its working directory, a worktree's path) is the canonical form of that directory joined with a fixed tail, the tail not resolved, so that absence and link checks keep their meaning. A path that may no longer exist resolves through its deepest existing ancestor, with the remaining components appended and `..` refused. Stored paths do not change: they are canonical today.

K-3. **The product's comparisons use it.** At least: local sync's observation (`src/repository/local_sync/observe.rs`, the worktree checks at about lines 110 to 140) and recovery (`src/repository/local_sync/recover.rs`, about 175 to 190); context retirement's paths built on `git.commondir()` (`admin()` in `src/repository/context_retirement/instance.rs` and the absence checks `absent_path` and `ref_file_absent` in `execution.rs` with their callers); the comparisons that treat two failed canonicalizations as equal (`src/repository/cleanup.rs`, `context_retirement/instance.rs`, `promotion/observe.rs`, `remote/sync.rs`); and the deleted-directory fallbacks of `read_registration` (`src/repository.rs`) and `with_transaction` (`src/repository/remote/state.rs`). The audit's full list is the design's; a site found later is added, not left.

K-4. **A source scan** (decision 8): a library test fails when non-test code under `src/` compares a path that libgit2 reports (`.path()`, `.workdir()`, `.commondir()`) with `==` or `!=`, strips a prefix from it, or joins onto `commondir()`, outside `path_identity`, except at the sites an allowlist names, each with the reason it is safe (both sides from the same accessor, or a deliberate exact match).

K-5. **Test-side paths.** Test support that creates a repository root, a world or a data directory in a temporary directory canonicalizes it, as several helpers already do; tests that look up a stored root by `LIKE '%/<name>'`, or build one with `/`, use the platform's form. Run B's path failures pass on Linux with `TMPDIR` through a symlink, and their Windows (`C:\Users\RUNNER~1\…`) and macOS (`/var/…`) counterparts pass on Build.

K-6. **Setup, closure and retirement under `core.autocrlf=true`** (decision 11): the six tests of run A outside the factory pass on Linux with `core.autocrlf=true` in Git's global configuration, by a fix of the product where the product compares checked-out bytes with blobs, or of a fixture where the fixture is the one that assumes LF. Each cause named.

K-7. **Line endings of the repository's files.** `.gitattributes` begins `* text=auto eol=lf`, so a checkout has LF line endings on every platform; the files already marked `-text` keep their bytes. No file's content in the index changes (every text file is LF there today).

K-8. **The Manage button** (decision 4): in Settings' managed repositories, a long path shrinks and is truncated so that the row's Manage button stays visible and clickable; a Linux test with a path long enough to push the button off screen today fails before the change and passes after.

K-9. **macOS's single causes**, each fixed or gated: the conflict and resolve-sheet tests press the save key the platform binds (`secondary-enter` is `cmd-enter` on macOS); the terminal-mode test ignores Darwin's `PENDIN` bit; `ssh_transport`'s `verify_through_agent` at its cause (by inference, a fake-agent socket path over macOS's 104-byte limit); `c4_conflict_read_display_path` on macOS; the APFS case-folding test (`refs/heads/manyhand\u{017f}/…`) and any other test whose subject macOS lacks, gated; the remaining failures (the design's table) fixed at their causes.

K-10. **Windows' single causes**, each fixed or gated: the CLI's key verbs report why `KeyStore::for_current_user` failed instead of a bare `internal_error`, and the cause is fixed; the factory's setup tests, whose dispatcher lock is Unix-only, are gated to Unix; the remaining failures (the design's table) fixed at their causes.

K-11. **The entry-limit tests on Windows** (decision 9): a regression-profile override for Windows only gives the five tests that create 100,001 entries enough time to finish, and they still test the real limit of 100,000.

K-12. **GitHub's Linux runners**: vh-pb7rv's two factory tests (descriptors the runner leaves open; the runner's resolver layout and older bubblewrap and passt), fixed in the product if the factory's hands sandbox inherits a descriptor it should not, or in the test if the test assumes a developer's terminal; vh-ve2se's confirm test and the three drafts tests that fail on slow runners wait for what they assert.

K-13. **Lints** (vh-g2tw6, vh-fq505): `cargo clippy --all-targets --all-features --locked -- -D warnings` and the desktop release lint pass on Windows and macOS, with code gated to the platforms that use it rather than lints allowed wholesale.

K-14. **Build's toolchain condition** (vh-2cp89): Build's and Regression's suite steps run only when the toolchain check succeeded.

K-15. **Gates listed** (decision 5): every test gated on a platform states its reason in code, and the review-ready comment lists them all, with the reason and the platforms, for the owner's approval before the close.

K-16. **The end state:** Build passes with `suite=ci` and with `suite=regression` on all four platforms (`platforms=all`), each job inside its timeout, apart from known flakes passing on retry. A failure that is a new flake gets a ticket and, with the owner's OK, a retry entry (AGENTS.md).

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | Done: the diff, the two CI runs, the two inventory runs (checkpoints 0 to 2) |
| K-2 | The module's table-driven unit tests: symlinks, an absent tail, `..` refused and a double failure on Linux; verbatim against plain prefixes, `/` against `\`, an 8.3 short name and case on Windows; `/var` against `/private/var` on macOS (the last two groups run on Build) |
| K-3 | Windows' local-sync and retirement failures pass in a filtered Build run; each changed site listed in a ticket comment |
| K-4 | The scan fails on a planted raw comparison (shown once, then removed) and passes on the tree |
| K-5 | Run B again on Linux with the change: no path failure; the counterparts pass in filtered Windows and macOS runs |
| K-6 | Run A's six pass under `core.autocrlf=true` on Linux; each cause in a ticket comment |
| K-7 | `git ls-files --eol` before and after: no `i/` change; the CRLF failures pass in a filtered Windows run |
| K-8 | The Linux test red before and green after; the macOS desktop failures pass in a filtered macOS run |
| K-9 to K-12 | Each failure of the design's tables passes in a filtered run, or is gated (K-15), with its cause in a ticket comment |
| K-13, K-14 | Build `suite=ci` green on Windows and macOS; actionlint clean |
| K-15 | The gate list in the review-ready comment, approved by the owner |
| K-16 | Build `suite=ci` and `suite=regression`, `platforms=all`, each dispatched with the owner's approval: links and results |
| Gates | The static gates; the local CI tier; the area's own tests for every changed path (AGENTS.md); runs A and B on Linux at the final SHA; `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green |

## Product-Owner Decisions

1. **Wave 08 gains Cycles 04 to 06** (2026-12-18), in the owner's order: the failures, then coverage and a smaller test set for the slow platforms, then speed; this Cycle folds in vh-nnt39's failures, vh-8wpw1, vh-8ntfh, vh-g2tw6, vh-fq505, vh-ve2se, vh-pb7rv and vh-2cp89. Rejected: a new Wave 09; working the tickets one by one.
2. **The filter and partitions first** (2026-12-18): Build's change, and one run listing every failure, before the plan. Rejected: the filter alone; the owner's own machines.
3. **Path identity: one rule, audited** (2026-12-18): one module, used at every comparison the audit finds. Rejected: fixing only the comparisons the failures show.
4. **The Manage button in the product** (2026-12-18): the path truncates, with a Linux test. Rejected: shorter fixture paths or a wider test window.
5. **Gates listed at review** (2026-12-18): a test whose subject is absent on a platform (a case-sensitive file system on APFS, a Unix signal, a Unix-only lock) may be gated to the platforms where it applies without asking one by one; each states its reason in code, and the review-ready comment lists them for approval before the close. A test that fails for any other reason is fixed, never gated. Rejected: asking for each.
6. **One Cycle, tasks by cause** (2026-12-18), path identity first. Rejected: splitting path identity into a Cycle of its own.
7. **`core.autocrlf=true`: measure, then decide** (2026-12-18). Rejected: pinning it off in fixtures and a follow-on; fixing everything regardless.
8. **A source scan guards path identity** (2026-12-18). Rejected: adding a nightly job with `TMPDIR` through a symlink; no guard.
9. **The entry-limit tests get a longer timeout on Windows** (2026-12-18), still testing the real limit. Rejected: a limit the tests can lower.
10. **The local measurement runs with the factory stopped** (2026-12-18).
11. **From the measurement** (2026-12-19): setup, closure and retirement are fixed under `core.autocrlf=true` here; the factory's 24 failures go to vh-w0nd1, filed with the owner's go-ahead. Rejected: all 31 here; pinning and a follow-on for all.
12. **The planning documents are managed documents** (standing owner preference, 2026-11-25), and the owner said to write them on 2026-12-18.

## Known Limits

- L-1. On macOS, whether `fs::canonicalize` gives a path's case as stored is not known here; a root typed in another case on APFS is not covered (design Unverified).
- L-2. Windows' JSON answers keep showing the verbatim form of a path.
- L-3. The SSH harness keeps only a failing case's observation lines, not its panic, so an SSH case that fails on Windows or macOS is diagnosed from its observations and code.
- L-4. GitHub's runners vary in speed (one Linux run 1.83 times slower than another on the same image): the nightly's 165-minute timeout can cut off a healthy run until Cycle 06 sets timeouts from several runs.
- L-5. The local reproductions are Linux's: run A stands for Windows' `core.autocrlf=true` and run B for macOS's `/var` and Windows' short names; Windows' verbatim and `C:/` forms show only on Windows.

## Open Questions

- The execution method, at approval: inline by a session, or subagent-driven (the owner's preference for implementers is Sonnet 5.5 high).
- Named edits to existing tests: many, mostly in test support (design Named Edits); one approval for the list, or per edit.
- If reporting `KeyStore::for_current_user`'s failure needs a result code the CLI does not have today, that is a contract change and goes to the owner.
- A follow-on ticket for Windows' verbatim paths in answers (L-2), if the owner wants one.

## Notes For Other Records

- **At approval:** promote the three documents to main, each with its own preview.
- **The Wave 08 save** owed after the first nightly under nextest adds Cycles 04 to 06 and Wave decisions 11 to 13 (drafted 2026-12-18).
- **During the Cycle:** a ticket for each new flake, with the owner's go-ahead; each filtered dispatch with the owner's approval.
- **At the close:** the folded tickets closed (vh-nnt39 with a comment that its failures are fixed and its speed is Cycle 06's).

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
| Planning | `core.autocrlf=true` | decision | Measured (decision 7), then setup and closure here, the factory to vh-w0nd1 (decision 11) | run A, checkpoint 3 |
| Planning | Keeping path identity | decision | A source scan (decision 8) | the owner's answer in chat |
| Planning | The entry-limit tests time out on Windows | decision | A Windows-only longer timeout (decision 9) | five TIMEOUTs at 600 s in run 50365398322 |
| Planning | `f3944d5a` broke Windows' OpenSSL build | settled | `012670a4`: the step under PowerShell | run 50331970003; `build.yml`'s comment on the SSH helpers |
